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

/**
 * The columns that are noise for someone already scoped to a tenant.
 *
 * The id and the timestamps are shown; the tenant is not, because the caller
 * only ever sees one tenant's rows.
 */
const HIDDEN_COLUMNS = new Set(["tenant_id"]);

/**
 * The columns that name a person.
 *
 * The raw id is not worth showing, but the name is: the server resolves it
 * and sends it beside the id.
 */
const PEOPLE_COLUMNS = new Set(["user_id", "assignee_id", "reporter_id"]);

/**
 * Pick the fields of a collection worth showing as table columns.
 *
 * The id and the timestamps lead; the tenant column is noise for anyone
 * already scoped to a tenant.
 */
export function visibleFields(collection: CollectionView): CollectionView["fields"] {
  return collection.fields.filter((field) => {
    if (HIDDEN_COLUMNS.has(field.name)) return false;
    // A person is shown by name, so the raw id column is hidden and the
    // resolved name takes its place.
    if (PEOPLE_COLUMNS.has(field.name)) return false;
    return true;
  });
}

/**
 * The columns of a collection that name a person.
 *
 * The raw id is not worth showing, but the name is: the server resolves it
 * and sends it beside the id.
 */
export function peopleFields(collection: CollectionView): CollectionView["fields"] {
  return collection.fields.filter((field) => PEOPLE_COLUMNS.has(field.name));
}

/**
 * The fields a user can fill in when creating a record.
 *
 * A person is picked by name, so the field is offered as a name rather than
 * as a number nobody can know.
 */
export function writableFields(collection: CollectionView): CollectionView["fields"] {
  return collection.fields.filter((field) => !HIDDEN_COLUMNS.has(field.name));
}
