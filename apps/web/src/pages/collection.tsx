import { useParams, useRouter } from "@tanstack/react-router";
import { useState } from "react";

import { Button, Dialog, DialogContent, DialogHeader, DialogTitle } from "@craft-zero/ui";

import type { RowRecord } from "@shared/index";

import { CollectionTable } from "../components/collection-table";
import { FieldStrip } from "../components/field-strip";
import { RecordForm } from "../components/record-form";
import { useSchema } from "../lib/use-schema";
import { PageHeader } from "../components/page-header";

/**
 * The page for one collection.
 *
 * Everything here is driven by the schema the server serves, so a new
 * collection appears in the app as soon as it is added to the registry.
 */
export function CollectionPage() {
  const { collection: name } = useParams({ strict: false }) as { collection?: string };
  const router = useRouter();
  const schema = useSchema();
  const [creating, setCreating] = useState(false);
  const [selected, setSelected] = useState<RowRecord | null>(null);
  const [editing, setEditing] = useState<RowRecord | null>(null);

  if (schema.isPending) {
    return <div className="p-6 font-mono text-sm text-pencil">Loading schema…</div>;
  }

  const collection = schema.data?.find((item) => item.name === name);

  if (!collection) {
    return (
      <div className="p-6">
        <PageHeader title={name ?? "Unknown"} />
        <p className="text-sm text-pencil">
          There is no collection called <span className="font-mono">{name}</span>.{" "}
          <button
            type="button"
            className="text-pine underline underline-offset-4"
            onClick={() => void router.navigate({ to: "/" })}
          >
            Back to the dashboard
          </button>
          .
        </p>
      </div>
    );
  }

  return (
    <div>
      <PageHeader
        title={collection.name}
        description={`${collection.fields.length} fields · ${
          collection.tenant_scoped ? "scoped to your tenant" : "visible to everyone"
        }`}
        action={
          <Button onClick={() => setCreating(true)}>New {singular(collection.name)}</Button>
        }
      />

      <FieldStrip collection={collection} />

      <CollectionTable collection={collection} onSelect={setSelected} />

      <Dialog open={creating} onOpenChange={setCreating}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>New {singular(collection.name)}</DialogTitle>
          </DialogHeader>
          <RecordForm
            collection={collection}
            onSaved={() => setCreating(false)}
            onCancel={() => setCreating(false)}
          />
        </DialogContent>
      </Dialog>

      <Dialog open={selected !== null} onOpenChange={(open) => !open && setSelected(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{singular(collection.name)} details</DialogTitle>
          </DialogHeader>
          {selected ? (
            <RecordDetails
              record={selected}
              onEdit={() => {
                setEditing(selected);
                setSelected(null);
              }}
            />
          ) : null}
        </DialogContent>
      </Dialog>

      <Dialog open={editing !== null} onOpenChange={(open) => !open && setEditing(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Edit {singular(collection.name)}</DialogTitle>
          </DialogHeader>
          {editing ? (
            <RecordForm
              collection={collection}
              record={editing}
              onSaved={() => setEditing(null)}
              onCancel={() => setEditing(null)}
            />
          ) : null}
        </DialogContent>
      </Dialog>
    </div>
  );
}

/** The details of one record. */
function RecordDetails({
  record,
  onEdit,
}: {
  record: RowRecord;
  onEdit?: () => void;
}) {
  const entries = Object.entries(record).filter(([key]) => key !== "tenant_id");

  return (
    <div className="flex flex-col gap-4">
      <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-[minmax(0,10rem)_1fr]">
        {entries.map(([key, value]) => (
          <div key={key} className="contents">
            <dt className="font-mono text-[11px] tracking-wide text-pencil">{key}</dt>
            <dd className="text-sm text-ink">
              {value === null || value === undefined || value === ""
                ? "—"
                : typeof value === "object"
                  ? JSON.stringify(value)
                  : String(value)}
            </dd>
          </div>
        ))}
      </dl>

      {onEdit ? (
        <div className="flex justify-end">
          <Button variant="ghost" onClick={onEdit}>
            Edit
          </Button>
        </div>
      ) : null}
    </div>
  );
}

/** The singular form of a collection name. */
function singular(name: string): string {
  if (name.endsWith("ies")) return name.slice(0, -3) + "y";
  if (name.endsWith("ses")) return name.slice(0, -2);
  if (name.endsWith("s")) return name.slice(0, -1);
  return name;
}
