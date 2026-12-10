import type { FlatGeometry, Size } from "../lib/engine";
import { sizeMm } from "../lib/format";

/** The bed from above, with the design where it will sit. Everything drawn is as the engine gave it. */
export function BedDiagram({ geometry, design }: { geometry: FlatGeometry; design: Size | null }) {
  const bed = geometry.working_area_mm;
  // A little room round the bed, so that a design over the edge can be seen to be over it.
  const pad = Math.max(bed.width, bed.height) * 0.06;
  return (
    <svg className="bed" viewBox={`${-pad} ${-pad} ${bed.width + 2 * pad} ${bed.height + 2 * pad}`} role="img" aria-label={`The bed, ${sizeMm(bed)}, with the design ${geometry.inside ? "inside it" : "reaching past its edge"}`}>
      <rect className="bed-area" x={0} y={0} width={bed.width} height={bed.height} rx={pad * 0.15} />
      {design && <rect className={`bed-design${geometry.inside ? "" : " outside"}`} x={geometry.position_mm.x} y={geometry.position_mm.y} width={design.width} height={design.height} />}
    </svg>
  );
}
