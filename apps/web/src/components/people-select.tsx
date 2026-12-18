import { useQuery } from "@tanstack/react-query";

import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@craft-zero/ui";

import { api } from "@shared/index";

/**
 * A picker for a person.
 *
 * The records that name a person hold its id, but nobody knows the numbers,
 * so the picker offers the names of the people of the tenant instead.
 */
export function PeopleSelect({
  value,
  onChange,
  id,
  placeholder = "Nobody",
}: {
  value: string;
  onChange: (value: string) => void;
  id?: string;
  placeholder?: string;
}) {
  const people = useQuery({
    queryKey: ["people"],
    queryFn: () => api.people(),
    // The people of a tenant change rarely; the list does not need to be
    // fetched on every render of a form.
    staleTime: 5 * 60_000,
  });

  return (
    <Select value={value || "none"} onValueChange={onChange}>
      <SelectTrigger id={id}>
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent>
        <SelectItem value="none">{placeholder}</SelectItem>
        {(people.data?.people ?? []).map((person) => (
          <SelectItem key={person.id} value={String(person.id)}>
            {person.name}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
