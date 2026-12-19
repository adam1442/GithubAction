/** Lane layout for the commit graph (pure). Input: commits newest → oldest with parent hashes. */
export interface GraphNode { hash: string; parents: string[] }
export interface GraphRow {
  col: number;
  color: number;
  /** A lane carried this commit down from above. */
  hasIn: boolean;
  /** Straight pass-through lanes. */
  passes: { col: number; color: number }[];
  /** Lanes converging into the node from above (merge sources). */
  ins: { col: number; color: number }[];
  /** Edges leaving the node downwards (one per parent). */
  outs: { col: number; color: number }[];
}
export interface GraphLayout { rows: GraphRow[]; width: number }

export const LANE_COLORS = 6;

export function layoutGraph(nodes: GraphNode[]): GraphLayout {
  const lanes: (string | null)[] = [];
  const laneColor: number[] = [];
  let nextColor = 0;
  let width = 1;
  const rows: GraphRow[] = [];
  const alloc = (hash: string): number => {
    let i = lanes.indexOf(null);
    if (i < 0) { i = lanes.length; lanes.push(null); }
    lanes[i] = hash;
    laneColor[i] = nextColor++ % LANE_COLORS;
    return i;
  };
  for (const n of nodes) {
    const incoming = lanes.map((h, i) => (h === n.hash ? i : -1)).filter((i) => i >= 0);
    const hasIn = incoming.length > 0;
    const col = hasIn ? incoming[0] : alloc(n.hash);
    const color = laneColor[col];
    const row: GraphRow = { col, color, hasIn, passes: [], ins: [], outs: [] };
    lanes.forEach((h, i) => { if (h !== null && h !== n.hash && i !== col) row.passes.push({ col: i, color: laneColor[i] }); });
    for (const i of incoming.slice(1)) { row.ins.push({ col: i, color: laneColor[i] }); lanes[i] = null; }
    lanes[col] = null;
    n.parents.forEach((p, k) => {
      const existing = lanes.indexOf(p);
      if (existing >= 0) { row.outs.push({ col: existing, color: laneColor[existing] }); return; }
      if (k === 0) { lanes[col] = p; row.outs.push({ col, color }); return; }
      const c = alloc(p);
      row.outs.push({ col: c, color: laneColor[c] });
    });
    while (lanes.length && lanes[lanes.length - 1] === null) lanes.pop();
    width = Math.max(width, lanes.length, col + 1);
    rows.push(row);
  }
  return { rows, width };
}
