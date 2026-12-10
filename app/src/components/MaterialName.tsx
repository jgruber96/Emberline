/*
 * A material's name, and the do-not-laser warning that goes wherever one is
 * named (brief section 5, decision 22).
 *
 * Every screen that names a material does it through `MaterialName`, so the
 * warning cannot be left off one of them. It warns and never refuses; and a
 * name that matches nothing has not been cleared, which is said where a
 * material is being chosen.
 */

import type { DoNotLaserEntry } from "../lib/engine";
import { count } from "../lib/format";
import { useDoNotLaser, useSafetySources } from "../state/safety";
import { Banner } from "./controls";
import { Icon } from "./icons";

/** A material's name, marked if it is on the do-not-laser list. */
export function MaterialName({ name }: { name: string }) {
  const check = useDoNotLaser(name);
  const listed = check.state === "checked" && check.matches.length > 0;
  return (
    <span className="material-name">
      {name}
      {listed && (
        <span className="chip danger" title={check.matches.map((entry) => `${entry.name}: ${entry.danger}`).join("\n")}>
          <Icon name="warning" size={12} />
          Do not laser
        </span>
      )}
      {check.state === "unchecked" && (
        <span className="chip caution" title={`It could not be held against the do-not-laser list: ${check.reason}`}>
          Not checked
        </span>
      )}
    </span>
  );
}

/** The pages an entry rests on. Their addresses are text to read or copy: the app links to nothing outside itself. */
function Sources({ entry }: { entry: DoNotLaserEntry }) {
  const sources = useSafetySources();
  return (
    <details className="sources">
      <summary>Who says so: {count(entry.sources.length, "source")}</summary>
      {sources ? (
        <ul>
          {entry.sources.map((id) => {
            const source = sources.get(id);
            return (
              <li key={id}>
                {source ? (
                  <>
                    {source.publisher}, “{source.title}”{source.dated && `, ${source.dated}`}
                    <span className="mono">{source.url}</span>
                  </>
                ) : (
                  id
                )}
              </li>
            );
          })}
        </ul>
      ) : (
        <p className="muted small">Fetching the sources…</p>
      )}
    </details>
  );
}

interface WarningProps {
  /** The material's name. */
  name: string;
  /** Where a material is being chosen: say of a name that matches nothing that it has not been cleared. */
  whenClear?: boolean;
}

/** The warning for a material on the do-not-laser list: what it is, what goes wrong, and who says so. */
export function DoNotLaserWarning({ name, whenClear }: WarningProps) {
  const check = useDoNotLaser(name);
  if (check.state === "checking" || name.trim() === "") return null;
  if (check.state === "unchecked") {
    return (
      <Banner tone="caution" title="This material could not be checked against the do-not-laser list">
        {check.reason}. That is not the same as clear: do not laser a material you cannot identify.
      </Banner>
    );
  }
  if (check.matches.length === 0) {
    if (!whenClear) return null;
    return (
      <p className="muted small not-cleared">
        “{name}” is not on the do-not-laser list. That does not clear it: the list goes by names, and a material you cannot identify should not be lasered at all.
      </p>
    );
  }
  return (
    <Banner tone="danger" title={`Do not laser: ${name}`}>
      {check.matches.map((entry) => (
        <div className="do-not-laser" key={entry.id}>
          <p>
            <strong>{entry.name}.</strong> {entry.danger}
          </p>
          {entry.note && <p className="muted">{entry.note}</p>}
          <Sources entry={entry} />
        </div>
      ))}
      <p className="small">{__APP_NAME__} warns and does not stop you: the decision is yours.</p>
    </Banner>
  );
}
