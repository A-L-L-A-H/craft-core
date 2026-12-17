import { cva, type VariantProps } from "class-variance-authority";
import type * as React from "react";

import { cn } from "../lib/cn";

export const badgeVariants = cva(
  "inline-flex items-center rounded-sm border px-1.5 py-0.5 text-xs font-medium",
  {
    variants: {
      tone: {
        neutral: "border-rule bg-desk text-graphite",
        pine: "border-pine/25 bg-pine/10 text-pine",
        moss: "border-moss/25 bg-moss/10 text-moss",
        amber: "border-amber/25 bg-amber/10 text-amber",
        oxide: "border-oxide/25 bg-oxide/10 text-oxide",
      },
    },
    defaultVariants: { tone: "neutral" },
  },
);

export interface BadgeProps
  extends React.HTMLAttributes<HTMLSpanElement>,
    VariantProps<typeof badgeVariants> {}

/** A small status chip. The label always carries the meaning. */
export const Badge = ({ className, tone, ...props }: BadgeProps) => (
  <span className={cn(badgeVariants({ tone }), className)} {...props} />
);
