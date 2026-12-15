import type { ReactNode } from "react";

type PanelShellProps = {
  title: string;
  className?: string;
  header?: ReactNode;
  children: ReactNode;
};

export function PanelShell({ title, className, header, children }: PanelShellProps) {
  return (
    <section className={`panel-shell ${className ?? ""}`.trim()}>
      {header ?? (
        <div className="bottom-content__header">
          <div className="bottom-content__heading">
            <h2>{title}</h2>
          </div>
        </div>
      )}
      <div className="panel-shell__body panel-shell__body--scroll">{children}</div>
    </section>
  );
}
