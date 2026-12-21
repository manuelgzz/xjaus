function androidWebView() {
  return /Android/i.test(globalThis.navigator?.userAgent ?? '');
}

function supportsControllerMapping() {
  return globalThis.navigator?.platform?.startsWith('Linux') || androidWebView();
}

// Linux can expose the Bluetooth controller and Steam virtual pads without
// Chromium's standard mapping. Only translate known raw layouts.
export function normalizePad(pad: Gamepad | null): Gamepad | null {
  if (!pad?.connected) return null;
  if (pad.mapping === 'standard') return pad;
  if (pad.mapping !== '' || !supportsControllerMapping()) return null;
  const {buttons:b, axes:a, id} = pad;
  const steam = /28de.*11ff/i.test(id);
  const wireless = /1949.*040a/i.test(id);
  if ((!steam && !wireless) || a.length !== 8 || b.length < (steam ? 11 : 10)) return null;
  const button = (value: number) => ({value, pressed:value > .5, touched:value > 0});
  const axis = (value: number) => button(Math.max(0,value));
  const buttons = steam
    ? [b[0],b[1],b[2],b[3],b[4],b[5],button((a[2]+1)/2),button((a[5]+1)/2),b[6],b[7],b[9],b[10]]
    : [b[0],b[1],b[2],b[3],b[4],b[5],button((a[2]+1)/2),button((a[5]+1)/2),b[6],b[7],b[8],b[9]];
  buttons.push(axis(-a[7]),axis(a[7]),axis(-a[6]),axis(a[6]),steam ? b[8] : b[10] ?? button(0));
  return {id, index:pad.index, connected:true, mapping:'standard', timestamp:pad.timestamp,
    axes:[a[0],a[1],a[3],a[4]], buttons, vibrationActuator:pad.vibrationActuator} as Gamepad;
}

// A raw trigger can report zero until its first device event. Once it
// reports a nonzero sample, zero means half travel for the rest of the connection.
export class StreamPadReader {
  private gestures = new Map<number, {
    id:string;
    guideUntil:number;
    chord?: {since:number, handled:boolean};
  }>();
  constructor(private toggleMenu: () => void = () => {}) {}
  private wirelessIndex?: number;

  // Linux can expose the extra KEY_MENU switch outside the Gamepad API.
  handleMenuKey = (event: KeyboardEvent) => {
    if (this.wirelessIndex === undefined || event.key !== 'ContextMenu' ||
        event.altKey || event.metaKey || event.ctrlKey || event.shiftKey || event.defaultPrevented) return;
    event.preventDefault();
    const state = this.gestures.get(this.wirelessIndex);
    if (state && !event.repeat) state.guideUntil = performance.now() + 120;
  };

  private pending = new Map<number, {id:string, left:boolean, right:boolean}>();

  reset() {
    this.pending.clear();
    this.wirelessIndex = undefined;
    this.gestures.clear();
  }

  read(raw: (Gamepad | null)[]): Gamepad[] {
    for (const [index, state] of this.pending) {
      if (!raw.some(p => p?.connected && p.index === index && p.id === state.id && p.mapping === '')) {
        this.pending.delete(index);
      }
    }
    const android = androidWebView();
    this.wirelessIndex = undefined;
    const active = new Set<number>();
    const pads: Gamepad[] = [];
    for (const source of raw) {
      const pad = normalizePad(source);
      if (!source || !pad) continue;
      if (source.mapping === '') {
        const state = this.pending.get(source.index) ?? {id:source.id, left:true, right:true};
        state.left = state.left && source.axes[2] === 0;
        state.right = state.right && source.axes[5] === 0;
        this.pending.set(source.index, state);
        // normalizePad constructs fresh buttons for raw axes.
        if (state.left) Object.assign(pad.buttons[6], {pressed:false,touched:false,value:0});
        if (state.right) Object.assign(pad.buttons[7], {pressed:false,touched:false,value:0});
      }
      // Android can reserve the system Guide key even on standard pads.
      const wireless = source.mapping === '' && /1949.*040a/i.test(source.id) && source.buttons.length === 10;
      if (wireless || (android && pad.buttons.length >= 10)) {
        if (wireless && !android) this.wirelessIndex = pad.index;
        active.add(pad.index);
        let state = this.gestures.get(pad.index);
        if (!state || state.id !== pad.id) {
          state = {id:pad.id, guideUntil:0};
          this.gestures.set(pad.index,state);
        }
        const view = pad.buttons[8].pressed, menu = pad.buttons[9].pressed;
        const now = performance.now();
        if (view && menu && !state.chord) state.chord = {since:now, handled:false};
        // Decide on first release or at the deadline, never both. Keep
        // consuming the remaining button until the user releases the pair.
        if (state.chord && !state.chord.handled) {
          if (now - state.chord.since >= 3000) {
            state.chord.handled = true;
            this.toggleMenu();
          } else if (!view || !menu) {
            state.chord.handled = true;
            state.guideUntil = now + 120;
          }
        }
        if (!view && !menu) state.chord = undefined;
        if (state.chord || now < state.guideUntil) {
          const buttons = [...pad.buttons];
          if (state.chord) buttons[8] = buttons[9] = {pressed:false,touched:false,value:0};
          if (now < state.guideUntil) buttons[16] = {pressed:true,touched:true,value:1};
          // Native Gamepad properties are prototype getters, not enumerable fields.
          pads.push({id:pad.id,index:pad.index,connected:true,mapping:pad.mapping,
            axes:pad.axes,buttons,timestamp:pad.timestamp,vibrationActuator:pad.vibrationActuator} as Gamepad);
          continue;
        }
      }
      pads.push(pad);
    }
    for (const index of this.gestures.keys()) if (!active.has(index)) this.gestures.delete(index);
    return pads;
  }
}

// Keep the first active controller in player one's slot until it disconnects.
export function primaryIndex(pads: Gamepad[], previous: number | undefined) {
  if (!supportsControllerMapping()) return undefined;
  if (pads.some(p => p.index === previous)) return previous;
  const active = pads.find(p => p.buttons.some(b => b.pressed)
    || p.axes.some(a => Math.abs(a) > .45));
  // With a raw Bluetooth controller and idle Steam slots, bind player one
  // before the first packet so pressing A doesn't disconnect another slot.
  return (active ?? pads.find(p => /1949.*040a/i.test(p.id)))?.index;
}

export function swapSlot(index: number, primary: number | undefined) {
  if (primary === undefined) return index;
  return index === primary ? 0 : index === 0 ? primary : index;
}
