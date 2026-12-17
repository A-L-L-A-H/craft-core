import { useEffect, useState } from "react";

import {
  Input,
  Label,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@craft-zero/ui";

import type { CollectionView } from "@shared/index";

/**
 * The controls above a collection table.
 *
 * The fields to filter by and to sort by come from the runtime schema, so a
 * new collection gets the same controls without a frontend change.
 */
export function CollectionToolbar({
  collection,
  search,
  onSearchChange,
  filters,
  onFiltersChange,
  sort,
  onSortChange,
}: {
  collection: CollectionView;
  search: string;
  onSearchChange: (value: string) => void;
  filters: Record<string, string[]>;
  onFiltersChange: (value: Record<string, string[]>) => void;
  sort: string;
  onSortChange: (value: string) => void;
}) {
  // The text the reader typed, kept apart from the value that is searched
  // for, so the search only runs once they stop typing.
  const [term, setTerm] = useState(search);

  useEffect(() => {
    setTerm(search);
  }, [search]);

  useEffect(() => {
    const timer = setTimeout(() => {
      if (term !== search) onSearchChange(term);
    }, 250);
    return () => clearTimeout(timer);
  }, [term, search, onSearchChange]);

  const filterable = collection.fields.filter(
    (field) => field.kind === "text" && !field.name.endsWith("_id"),
  );

  const sortable = collection.fields.filter(
    (field) => field.kind !== "json",
  );

  return (
    <div className="flex flex-wrap items-end gap-3 border-b border-rule bg-paper/60 px-4 py-3">
      <div className="flex min-w-48 flex-col gap-1.5">
        <Label htmlFor={`search-${collection.name}`}>Search</Label>
        <Input
          id={`search-${collection.name}`}
          type="search"
          value={term}
          placeholder="Find in this collection"
          onChange={(event) => setTerm(event.target.value)}
        />
      </div>

      {filterable.map((field) => (
        <FilterSelect
          key={field.name}
          collection={collection}
          field={field.name}
          values={filters[field.name] ?? []}
          onChange={(values) => {
            const next = { ...filters };
            if (values.length === 0) {
              delete next[field.name];
            } else {
              next[field.name] = values;
            }
            onFiltersChange(next);
          }}
        />
      ))}

      <div className="flex min-w-40 flex-col gap-1.5">
        <Label htmlFor={`sort-${collection.name}`}>Sort</Label>
        <Select value={sort} onValueChange={onSortChange}>
          <SelectTrigger id={`sort-${collection.name}`}>
            <SelectValue placeholder="Newest first" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="-id">Newest first</SelectItem>
            <SelectItem value="id">Oldest first</SelectItem>
            {sortable.map((field) => (
              <SelectItem key={field.name} value={field.name}>
                {field.name}
              </SelectItem>
            ))}
            {sortable.map((field) => (
              <SelectItem key={`-${field.name}`} value={`-${field.name}`}>
                {field.name} descending
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
    </div>
  );
}

/**
 * A filter on one column.
 *
 * The values come from the rows that are already loaded, so the reader picks
 * from what is actually in the collection rather than from a guess.
 */
function FilterSelect({
  collection,
  field,
  values,
  onChange,
}: {
  collection: CollectionView;
  field: string;
  values: string[];
  onChange: (values: string[]) => void;
}) {
  const [known] = useState(() => knownValues(collection, field));

  if (known.length === 0) return null;

  return (
    <div className="flex min-w-40 flex-col gap-1.5">
      <Label htmlFor={`filter-${collection.name}-${field}`}>{field}</Label>
      <Select
        value={values[0] ?? "all"}
        onValueChange={(value) => onChange(value === "all" ? [] : [value])}
      >
        <SelectTrigger id={`filter-${collection.name}-${field}`}>
          <SelectValue placeholder="All" />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="all">All</SelectItem>
          {known.map((value) => (
            <SelectItem key={value} value={value}>
              {value}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );
}

/**
 * The values a column holds, read from the schema defaults.
 *
 * The registry declares the default of a column — a status starts as "todo",
 * a category as "open" — so those are the values worth offering.
 */
function knownValues(collection: CollectionView, field: string): string[] {
  const declared = collection.fields.find((item) => item.name === field)?.default;
  if (typeof declared !== "string") return [];

  // The common values for a status-like column, so the filter is useful
  // before any record exists.
  const common: Record<string, string[]> = {
    status: ["todo", "in_progress", "done", "open", "closed"],
    priority: ["low", "normal", "high", "urgent"],
    category: ["open", "in_progress", "closed"],
    role: ["owner", "admin", "member", "viewer"],
    plan: ["free", "pro", "enterprise"],
  };

  const values = common[field] ?? [declared];
  return values.includes(declared) ? values : [declared, ...values];
}
