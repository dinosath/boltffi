# Java JNI Demo (Maven)

This example generates a plain Java Maven module using the JNI backend (Java 17+).

## Generate + Pack

```bash
boltffi pack maven --regenerate
```

Outputs land in `dist/java`:

- `pom.xml`
- `src/main/java/.../JavaJni.java`
- `src/main/c/java-jni.h`
- `src/main/c/jni_glue.c`

## Notes

- JNI backend targets Java 17+.
