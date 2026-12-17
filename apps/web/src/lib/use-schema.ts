import { useQuery } from "@tanstack/react-query";

import { api, type CollectionView } from "@shared/index";

/** Load the collection registry from the server. */
export function useSchema() {
  return useQuery({
    queryKey: ["schema"],
    queryFn: () => api.collections(),
    staleTime: 5 * 60_000,
  });
}

/** The columns worth showing in a table for a collection. */
const HIDDEN_COLUMNS = new Set(["tenant_id", "user_id", "reporter_id", "assignee_id"]);

/**
 * Pick the fields of a collection worth showing as table columns.
 *
 * The id and the timestamps lead; the tenant and user columns are noise for
 * anyone already scoped to a tenant.
 */
export function visibleFields(collection: CollectionView): CollectionView["fields"] {
  return collection.fields.filter((field) => !HIDDEN_COLUMNS.has(field.name));
}

/** The fields a user can fill in when creating a record. */
export function writableFields(collection: CollectionView): CollectionView["fields"] {
  return collection.fields.filter((field) => !HIDDEN_COLUMNS.has(field.name));
}
