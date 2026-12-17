import { useMemo } from "react";

import { cn } from "@craft-zero/ui";

import type { CollectionView, FieldView } from "@shared/index";

/**
 * The field strip: the signature element of this interface.
 *
 * Because the domain is defined at runtime, the names and types of a
 * collection's fields are real information the user needs. Showing them makes
 * the schema legible instead of hiding it.
 */
export function FieldStrip({
  collection,
  className,
}: {
  collection: CollectionView;
  className?: string;
}) {
  const fields = useMemo(
    () => collection.fields.filter((field) => field.name !== "tenant_id"),
    [collection],
  );

  return (
    <div
      className={cn(
        "flex flex-wrap items-baseline gap-x-4 gap-y-1 border-y border-rule bg-paper/60 px-4 py-2",
        className,
      )}
    >
      <span className="font-mono text-[11px] tracking-wide text-pencil">fields</span>
      {fields.map((field) => (
        <span key={field.name} className="flex items-baseline gap-1.5">
          <span className="font-mono text-[11px] text-ink">{field.name}</span>
          <FieldType field={field} />
        </span>
      ))}
    </div>
  );
}

/** The type of a field, shown as a quiet mono caption. */
function FieldType({ field }: { field: FieldView }) {
  const label = field.kind.startsWith("ref:") ? `→ ${field.kind.slice(4)}` : field.kind;

  return (
    <span className="font-mono text-[10px] tracking-wide text-pencil/80">
      {label}
      {field.required ? "*" : ""}
    </span>
  );
}
