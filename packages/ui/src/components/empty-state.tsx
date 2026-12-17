import type * as React from "react";

import { cn } from "../lib/cn";

export interface EmptyStateProps extends React.HTMLAttributes<HTMLDivElement> {
  title: string;
  /** What the user can do next. */
  description?: string;
  action?: React.ReactNode;
}

/**
 * An empty screen is an invitation to act: it says what is missing and how to
 * add it.
 */
export const EmptyState = ({
  title,
  description,
  action,
  className,
  ...props
}: EmptyStateProps) => (
  <div
    className={cn(
      "flex flex-col items-start gap-2 rounded-sm border border-dashed border-rule px-5 py-8",
      className,
    )}
    {...props}
  >
    <p className="font-serif text-base font-semibold text-ink">{title}</p>
    {description ? <p className="max-w-prose text-sm text-pencil">{description}</p> : null}
    {action ? <div className="mt-2">{action}</div> : null}
  </div>
);
