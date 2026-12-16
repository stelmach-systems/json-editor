type Wraps = [number, number][];
export function rowCount(lines:number, wraps:Wraps) {
  return lines + (wraps[wraps.length-1]?.[1] ?? 0);
}
function lowerBound(data:Wraps, value:number, visual:boolean) {
  let lo=0, hi=data.length;
  while (lo<hi) {
    const mid=(lo+hi)>>>1;
    const [line,extra]=data[mid];
    if (line+(visual ? extra:0)<value) lo=mid+1;
    else hi=mid;
  }
  return lo;
}
export function visualRow(wraps:Wraps,line:number,column=0) {
  const i=lowerBound(wraps,line,false);
  const prior=wraps[i-1]?.[1] ?? 0;
  return line+prior+(wraps[i]?.[0]===line ? Math.min(wraps[i][1]-prior,Math.floor(column/160)) : 0);
}
export function position(wraps:Wraps,row:number) {
  const i=lowerBound(wraps,row,true);
  const prior=wraps[i-1]?.[1] ?? 0;
  const line=Math.min(row-prior,wraps[i]?.[0] ?? Infinity);
  return {line,column:(row-prior-line)*160};
}
