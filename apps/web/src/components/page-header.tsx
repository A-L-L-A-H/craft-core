import type { ReactNode } from "react";

/** A page heading with an optional action on the right. */
export function PageHeader({
  title,
  description,
  action,
}: {
  title: string;
  description?: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-wrap items-start justify-between gap-3 border-b border-rule bg-paper px-4 py-4">
      <div className="min-w-0">
        <h1 className="font-serif text-xl font-semibold tracking-tight text-ink">{title}</h1>
        {description ? (
          <p className="mt-0.5 text-sm text-pencil">{description}</p>
        ) : null}
      </div>
      {action ? <div className="flex items-center gap-2">{action}</div> : null}
    </div>
  );
}
