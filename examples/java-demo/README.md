# Java Demo (Maven)

This example shows how to generate a plain Java Maven module using `boltffi pack maven`.

## Choose Backend

Pick a backend by copying the matching config file:

```bash
cp boltffi.jni.toml boltffi.toml
# or
cp boltffi.ffm.toml boltffi.toml
```

## Generate + Pack

```bash
boltffi pack maven --regenerate
```

Outputs land in `dist/java`:

- `pom.xml`
- `src/main/java/.../JavaDemo.java`
- `src/main/c/java-demo.h`
- `src/main/c/jni_glue.c` (JNI backend only)

## Notes

- JNI backend targets Java 17+.
- FFM backend targets Java 22+.
