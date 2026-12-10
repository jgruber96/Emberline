import type { ReactNode } from "react";

interface ScreenProps {
  title: ReactNode;
  /** A sentence or two on what the screen is for. */
  lead?: ReactNode;
  /** What sits at the right of the heading. */
  aside?: ReactNode;
  children: ReactNode;
  /** What runs along the bottom: the way on. */
  footer?: ReactNode;
  /** A body that fills the screen and scrolls its own parts, such as a workspace. */
  fill?: boolean;
}

/** The frame every screen has: a heading, a body that scrolls, and a foot. */
export function Screen({ title, lead, aside, children, footer, fill }: ScreenProps) {
  return (
    <div className="screen">
      <header className="screen-head">
        <div>
          <h1>{title}</h1>
          {lead && <p>{lead}</p>}
        </div>
        {aside}
      </header>
      <div className={`screen-body${fill ? " fill" : ""}`}>{children}</div>
      {footer && <footer className="screen-foot">{footer}</footer>}
    </div>
  );
}
