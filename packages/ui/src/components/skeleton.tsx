import type * as React from "react";

import { cn } from "../lib/cn";

/** A loading placeholder. */
export const Skeleton = ({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) => (
  <div className={cn("animate-pulse rounded-sm bg-desk", className)} {...props} />
);
