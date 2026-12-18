import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";

import {
  Badge,
  Button,
  EmptyState,
  Skeleton,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@craft-zero/ui";

import { api, type CollectionView, type RowRecord } from "@shared/index";

import { peopleFields, visibleFields } from "../lib/use-schema";

import { CollectionToolbar } from "./collection-toolbar";

/** The tone of a status chip, chosen from the value itself. */
function toneFor(value: unknown): "neutral" | "pine" | "moss" | "amber" | "oxide" {
  if (typeof value !== "string") return "neutral";
  const v = value.toLowerCase();
  if (["done", "closed", "resolved", "active", "published", "completed"].includes(v)) {
    return "moss";
  }
  if (["in_progress", "doing", "open", "review"].includes(v)) return "amber";
  if (["blocked", "cancelled", "canceled", "failed", "overdue"].includes(v)) return "oxide";
  if (["todo", "planned", "draft"].includes(v)) return "pine";
  return "neutral";
}

/** Is this field a status-like column that deserves a chip? */
function isStatusField(name: string): boolean {
  return ["status", "priority", "role", "category", "plan"].includes(name);
}

/** The heading of the column that names a person. */
function labelOf(field: string): string {
  if (field === "assignee_id") return "assignee";
  if (field === "reporter_id") return "reporter";
  if (field === "user_id") return "user";
  return field;
}

/**
 * The table for a collection, generated from the runtime schema.
 */
export function CollectionTable({
  collection,
  onSelect,
}: {
  collection: CollectionView;
  onSelect?: (record: RowRecord) => void;
}) {
  const queryClient = useQueryClient();
  const fields = visibleFields(collection);
  const people = peopleFields(collection);
  const [error, setError] = useState<string | null>(null);

  // The controls the reader has set. They are the query, so the table always
  // shows what was asked for.
  const [search, setSearch] = useState("");
  const [filters, setFilters] = useState<Record<string, string[]>>({});
  const [sort, setSort] = useState("-id");
  const [page, setPage] = useState(1);

  const query = useQuery({
    queryKey: ["records", collection.name, { search, filters, sort, page }],
    queryFn: () =>
      api.list(collection.name, {
        per_page: 25,
        page,
        sort,
        search: search || undefined,
        filter: filters,
      }),
  });

  const remove = useMutation({
    mutationFn: (id: number) => api.remove(collection.name, id),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["records", collection.name] });
      setError(null);
    },
    onError: (err: Error) => setError(err.message),
  });

  // A new search or filter starts again at the first page; the reader is
  // looking at a different set of rows now.
  const onSearchChange = useCallback((value: string) => {
    setSearch(value);
    setPage(1);
  }, []);
  const onFiltersChange = useCallback((value: Record<string, string[]>) => {
    setFilters(value);
    setPage(1);
  }, []);
  const onSortChange = useCallback((value: string) => {
    setSort(value);
    setPage(1);
  }, []);

  if (query.isPending) {
    return (
      <div className="flex flex-col gap-2 p-4">
        {Array.from({ length: 5 }, (_, index) => (
          <Skeleton key={index} className="h-9 w-full" />
        ))}
      </div>
    );
  }

  if (query.isError) {
    return (
      <div className="p-4">
        <EmptyState
          title="Could not load this collection"
          description={(query.error as Error).message}
        />
      </div>
    );
  }

  const { data, meta } = query.data;
  const filtered = search !== "" || Object.keys(filters).length > 0;

  return (
    <div>
      <CollectionToolbar
        collection={collection}
        search={search}
        onSearchChange={onSearchChange}
        filters={filters}
        onFiltersChange={onFiltersChange}
        sort={sort}
        onSortChange={onSortChange}
      />

      {error ? (
        <p className="border-b border-oxide/30 bg-oxide/10 px-4 py-2 text-sm text-oxide">
          {error}
        </p>
      ) : null}

      {data.length === 0 ? (
        <div className="p-4">
          {filtered ? (
            <EmptyState
              title="Nothing matched"
              description="No record in this collection matches what you asked for."
            />
          ) : (
            <EmptyState
              title={`No ${collection.name} yet`}
              description={`Records you add to ${collection.name} show up here, scoped to your tenant.`}
            />
          )}
        </div>
      ) : (
        <Table>
          <TableHeader>
            <TableRow>
              {fields.map((field) => (
                <TableHead key={field.name}>{field.name}</TableHead>
              ))}
              {people.map((field) => (
                <TableHead key={`${field.name}_label`}>{labelOf(field.name)}</TableHead>
              ))}
              <TableHead className="w-20 text-right">Actions</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {data.map((record) => (
              <TableRow
                key={record.id}
                className={onSelect ? "cursor-pointer" : undefined}
                onClick={onSelect ? () => onSelect(record) : undefined}
              >
                {fields.map((field) => (
                  <TableCell key={field.name}>
                    <CellValue
                      field={field.name}
                      value={record[field.name]}
                      label={record[`${field.name}_label`]}
                    />
                  </TableCell>
                ))}
                {people.map((field) => (
                  <TableCell key={`${field.name}_label`}>
                    <CellValue
                      field={field.name}
                      value={record[field.name]}
                      label={record[`${field.name}_label`]}
                    />
                  </TableCell>
                ))}
                <TableCell className="text-right">
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={(event) => {
                      event.stopPropagation();
                      remove.mutate(record.id);
                    }}
                  >
                    Delete
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}

      <Pagination meta={meta} onPageChange={setPage} />
    </div>
  );
}

/**
 * The controls that move between the pages of a collection.
 */
function Pagination({
  meta,
  onPageChange,
}: {
  meta: { page: number; per_page: number; total: number; total_pages: number };
  onPageChange: (page: number) => void;
}) {
  const pages = Math.max(meta.total_pages, 1);

  return (
    <div className="flex flex-wrap items-center justify-between gap-3 border-t border-rule px-4 py-2">
      <p className="font-mono text-[11px] text-pencil">
        {meta.total} {meta.total === 1 ? "record" : "records"} · page {meta.page} of {pages}
      </p>

      {pages > 1 ? (
        <div className="flex items-center gap-2">
          <Button
            variant="ghost"
            size="sm"
            disabled={meta.page <= 1}
            onClick={() => onPageChange(meta.page - 1)}
          >
            Previous
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={meta.page >= pages}
            onClick={() => onPageChange(meta.page + 1)}
          >
            Next
          </Button>
        </div>
      ) : null}
    </div>
  );
}

/**
 * Render one cell value.
 *
 * A field that points at another row shows the name of that row beside its
 * id, so a reader sees "Getting started" rather than "3".
 */
function CellValue({
  field,
  value,
  label,
}: {
  field: string;
  value: unknown;
  label?: unknown;
}) {
  if (value === null || value === undefined || value === "") {
    return <span className="text-pencil/60">—</span>;
  }

  if (isStatusField(field) && typeof value === "string") {
    return <Badge tone={toneFor(value)}>{value.replace(/_/g, " ")}</Badge>;
  }

  if (typeof value === "boolean") {
    return <Badge tone={value ? "pine" : "neutral"}>{value ? "yes" : "no"}</Badge>;
  }

  if (typeof value === "object") {
    return <span className="font-mono text-xs text-graphite">{"{…}"}</span>;
  }

  // A reference: the name of the row it points at, with the id beside it.
  if (typeof label === "string" && label) {
    return (
      <span className="flex items-baseline gap-1.5">
        <span className="text-ink">{label}</span>
        <span className="font-mono text-[11px] text-pencil/70">#{String(value)}</span>
      </span>
    );
  }

  if (field.endsWith("_id") || field === "id") {
    return <span className="font-mono text-xs text-graphite">{String(value)}</span>;
  }

  return <span className="text-ink">{String(value)}</span>;
}
