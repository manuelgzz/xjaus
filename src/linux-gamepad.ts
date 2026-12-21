// Linux can expose the Bluetooth controller and Steam virtual pads without
// Chromium's standard mapping. Only translate known raw layouts.
export function normalizePad(pad: Gamepad | null): Gamepad | null {
  if (!pad?.connected) return null;
  if (pad.mapping === 'standard') return pad;
  if (pad.mapping !== '' || !navigator.platform?.startsWith('Linux')) return null;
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
  private pending = new Map<number, {id:string, left:boolean, right:boolean}>();

  reset() { this.pending.clear(); }

  read(raw: (Gamepad | null)[]): Gamepad[] {
    for (const [index, state] of this.pending) {
      if (!raw.some(p => p?.connected && p.index === index && p.id === state.id && p.mapping === '')) {
        this.pending.delete(index);
      }
    }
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
      pads.push(pad);
    }
    return pads;
  }
}

// Keep the first active controller in player one's slot until it disconnects.
export function primaryIndex(pads: Gamepad[], previous: number | undefined) {
  if (!globalThis.navigator?.platform?.startsWith('Linux')) return undefined;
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
