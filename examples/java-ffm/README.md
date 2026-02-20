# Java FFM Demo (Maven)

This example generates a plain Java Maven module using the FFM backend (Java 22+).

## Generate + Pack

```bash
boltffi pack maven --regenerate
```

Outputs land in `dist/java`:

- `pom.xml`
- `src/main/java/.../JavaFfm.java`
- `src/main/c/java-ffm.h`

## Notes

- FFM backend targets Java 22+.
