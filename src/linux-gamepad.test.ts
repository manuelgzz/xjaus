import {afterEach, expect, it, vi} from 'vitest';
import {normalizePad, primaryIndex, swapSlot, StreamPadReader} from './linux-gamepad';

afterEach(() => { vi.unstubAllGlobals(); });

it.each(['1949:040a','28de:11ff'])('uses raw Linux controller %s alongside an idle built-in pad', id => {
  vi.stubGlobal('navigator',{platform:'Linux x86_64'});
  const raw = {id, connected:true, mapping:'', index:3,
    buttons:Array.from({length:id.startsWith('1949') ? 10 : 11},(_,i)=>({pressed:i===0,value:Number(i===0)})),
    axes:[0,0,-1,0,0,-1,1,-1]} as unknown as Gamepad;
  const external = normalizePad(raw)!;
  expect(external.buttons[0].pressed).toBe(true);
  expect(external.buttons[6].value).toBe(0);
  expect(external.buttons[12].pressed).toBe(true);
  expect(external.buttons[15].pressed).toBe(true);
  const idle = {...external,id:'Steam',index:0,buttons:[],axes:[]};
  const primary = primaryIndex([idle,external],undefined);
  expect(primary).toBe(3);
  expect(swapSlot(3,primary)).toBe(0);
  expect(swapSlot(0,primary)).toBe(3);
  expect(primaryIndex([idle],primary)).toBeUndefined();
  expect(normalizePad({...raw,id:'unknown'})).toBeNull();
  expect(normalizePad(external)).toBe(external);
});

it('assigns the wireless controller before the first button press alongside idle Steam slots', () => {
  vi.stubGlobal('navigator',{platform:'Linux x86_64'});
  const steam = {index:1,id:'28de:11ff',buttons:[],axes:[]} as unknown as Gamepad;
  const wireless = {...steam,id:'Xbox Wireless Controller (Vendor: 1949 Product: 040a)',index:2};
  const primary = primaryIndex([steam,wireless],undefined);
  expect(primary).toBe(2);
  expect(swapSlot(2,primary)).toBe(0);
  expect(primaryIndex([steam,wireless],primary)).toBe(2);
  expect(primaryIndex([steam],primary)).toBeUndefined();
});

it('ignores initial zero trigger samples independently and preserves half travel after movement', () => {
  vi.stubGlobal('navigator',{platform:'Linux x86_64'});
  const reader = new StreamPadReader();
  const pad = {index:2,connected:true,id:'1949:040a',mapping:'',buttons:Array(10).fill({value:0,pressed:false}),axes:Array(8).fill(0)} as unknown as Gamepad;
  const read = (left:number,right:number) => reader.read([{...pad,axes:[0,0,left,0,0,right,0,0]}])[0]
    .buttons.slice(6,8).map(b => b.value);
  expect(read(0,0)).toEqual([0,0]);
  expect(read(1,0)).toEqual([1,0]);
  expect(read(0,-1)).toEqual([.5,0]);
  expect(read(-1,0)).toEqual([0,.5]);
  reader.read([null]);
  expect(read(0,0)).toEqual([0,0]);
  expect(read(-1,1)).toEqual([0,1]);
  reader.reset();
  expect(read(0,0)).toEqual([0,0]);
});
