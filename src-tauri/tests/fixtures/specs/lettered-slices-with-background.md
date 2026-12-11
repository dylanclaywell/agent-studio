# #356 — Move the searches to the new query layer

The heading layout of a real spec (ResearchFunding #356), with its text replaced: lettered
slices, an unnumbered "background" heading among them, and checkboxes in other sections.

## Objective

Move the searches over without changing their results.

## Acceptance criteria

- [x] The first search runs through the new layer.
- [ ] Every search runs through the new layer.

## Slices

### [x] Slice 1 — Map the column and move its read-back

Body text.

```markdown
### [ ] Slice 9 — A heading quoted in a code block doesn't count
```

### [x] Slice 2 — Candidate search in the new layer

Body text.

### [x] Slice 3 — Second search and the remaining read-backs

Body text.

### [x] Slice 4a — One shared filter, and the main search on it

Body text.

### [ ] Slice 4b — Lexical search on the same filter; delete the old copies

Body text.

### Slice 4 background — The main search (`SearchRepository.SearchAsync`)

Not a slice: no checkbox.

## Risks

None worth noting.
