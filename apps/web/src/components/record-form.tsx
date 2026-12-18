import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { Button, Input, Label } from "@craft-zero/ui";

import { api, type CollectionView, type FieldView, type RowRecord } from "@shared/index";

import { writableFields } from "../lib/use-schema";

import { PeopleSelect } from "./people-select";

/**
 * A form for one collection, built from the runtime schema.
 *
 * The form is generated from the field list, so a new field on the server
 * appears here without a frontend change. It serves both creating and
 * editing: pass a record to edit an existing row, leave it out to create a
 * new one.
 */
export function RecordForm({
  collection,
  record,
  onSaved,
  onCancel,
}: {
  collection: CollectionView;
  /** The row to edit. Omitted for a new record. */
  record?: RowRecord | null;
  onSaved?: (id: number) => void;
  onCancel?: () => void;
}) {
  const queryClient = useQueryClient();
  const fields = writableFields(collection);
  const editing = record !== undefined && record !== null;

  const [values, setValues] = useState<Record<string, string>>(() =>
    editing ? initialValues(fields, record) : {},
  );
  const [error, setError] = useState<string | null>(null);

  const mutation = useMutation({
    mutationFn: (payload: Record<string, unknown>) =>
      editing
        ? api.update(collection.name, record.id, payload)
        : api.create(collection.name, payload),
    onSuccess: (saved) => {
      void queryClient.invalidateQueries({ queryKey: ["records", collection.name] });
      setError(null);
      onSaved?.(saved.id);
    },
    onError: (err: Error) => {
      setError(err.message);
    },
  });

  const submit = (event: React.FormEvent) => {
    event.preventDefault();
    setError(null);

    // Only send the fields the user filled in; the server fills in the rest.
    const payload: Record<string, unknown> = {};
    for (const field of fields) {
      const raw = values[field.name];
      if (raw === undefined || raw === "") continue;
      payload[field.name] = coerce(field, raw);
    }

    mutation.mutate(payload);
  };

  const label = singular(collection.name);

  return (
    <form onSubmit={submit} className="flex flex-col gap-4">
      <div className="grid gap-4 sm:grid-cols-2">
        {fields.map((field) => (
          <div key={field.name} className="flex flex-col gap-1.5">
            <Label htmlFor={`field-${field.name}`}>
              {field.name}
              {field.required ? <span className="ml-0.5 text-oxide">*</span> : null}
            </Label>
            {isPeopleField(field) ? (
              <PeopleSelect
                id={`field-${field.name}`}
                value={values[field.name] ?? ""}
                onChange={(value) =>
                  setValues((prev) => ({ ...prev, [field.name]: value }))
                }
              />
            ) : (
              <Input
                id={`field-${field.name}`}
                type={inputType(field)}
                value={values[field.name] ?? ""}
                placeholder={placeholderFor(field)}
                onChange={(event) =>
                  setValues((prev) => ({ ...prev, [field.name]: event.target.value }))
                }
              />
            )}
          </div>
        ))}
      </div>

      {error ? (
        <p className="rounded-sm border border-oxide/30 bg-oxide/10 px-3 py-2 text-sm text-oxide">
          {error}
        </p>
      ) : null}

      <div className="flex items-center gap-2">
        <Button type="submit" disabled={mutation.isPending}>
          {mutation.isPending ? "Saving…" : editing ? `Save ${label}` : `Create ${label}`}
        </Button>
        {onCancel ? (
          <Button type="button" variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
        ) : null}
      </div>
    </form>
  );
}

/** Is this field one that names a person? */
function isPeopleField(field: FieldView): boolean {
  return ["user_id", "assignee_id", "reporter_id"].includes(field.name);
}

/**
 * The starting values for an edit.
 *
 * The stored value is rendered back into the input as text, so a number or a
 * boolean comes back as the string the input expects.
 */
function initialValues(fields: FieldView[], record: RowRecord): Record<string, string> {
  const values: Record<string, string> = {};

  for (const field of fields) {
    const value = record[field.name];
    if (value === null || value === undefined) continue;
    values[field.name] = stringify(value);
  }

  return values;
}

/** Render a stored value as the text an input holds. */
function stringify(value: unknown): string {
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  if (value instanceof Date) return value.toISOString();
  return JSON.stringify(value);
}

/** Coerce a raw input string into the type the field expects. */
function coerce(field: FieldView, raw: string): unknown {
  switch (field.kind) {
    case "int":
      return Number.parseInt(raw, 10);
    case "float":
      return Number.parseFloat(raw);
    case "bool":
      return raw === "true";
    case "json":
      try {
        return JSON.parse(raw);
      } catch {
        return raw;
      }
    default:
      return raw;
  }
}

/** The input type for a field. */
function inputType(field: FieldView): string {
  switch (field.kind) {
    case "int":
    case "float":
      return "number";
    case "datetime":
      return "datetime-local";
    case "bool":
      return "text";
    default:
      return "text";
  }
}

/** A hint of what to type. */
function placeholderFor(field: FieldView): string {
  switch (field.kind) {
    case "int":
      return "0";
    case "float":
      return "0.0";
    case "bool":
      return "true or false";
    case "json":
      return '{"key": "value"}';
    case "datetime":
      return "";
    default:
      return field.required ? "Required" : "Optional";
  }
}

/** The singular form of a collection name. */
function singular(name: string): string {
  if (name.endsWith("ies")) return name.slice(0, -3) + "y";
  if (name.endsWith("ses")) return name.slice(0, -2);
  if (name.endsWith("s")) return name.slice(0, -1);
  return name;
}
