# Java Bindings for BoltFFI

This document describes the newly added Java bindings support for BoltFFI.

## Overview

Java bindings have been added to BoltFFI, allowing you to generate Java code that interfaces with Rust libraries through JNI (Java Native Interface), similar to how Kotlin bindings work.

## What Was Added

### Core Components

1. **Java Rendering Module** (`boltffi_bindgen/src/render/java/`)
   - `mod.rs` - Module definition and options
   - `plan.rs` - Data structures for Java code generation
   - `lower.rs` - Converts IR to Java-specific plan
   - `emit.rs` - Helper functions for code emission
   - `primitives.rs` - Primitive type mappings (Rust → Java)
   - `names.rs` - Naming convention utilities (snake_case → camelCase, PascalCase)
   - `templates.rs` - Template rendering

2. **Java Templates**
   - `boltffi_bindgen/src/render/java/templates/java/module.txt` - Main Java code template

3. **CLI Integration**
   - Added `Java` to `GenerateTargetArg` enum
   - Added `GenerateTarget::Java` variant
   - Implemented `generate_java()` function in `commands/generate.rs`

4. **Configuration**
   - Updated `askama.toml` to include Java templates directory
   - Java bindings reuse the Android Kotlin configuration for now

## Usage

### Generate Java Bindings

```bash
# Generate Java bindings
boltffi generate java

# Generate all bindings including Java
boltffi generate all
```

### Output

Java bindings are generated to the same output directory as Kotlin bindings (configured in `boltffi.toml` under `targets.android.kotlin.output`). The generated files include:

- **Java source file**: `{package}/{ModuleName}.java` - Contains classes, enums, records, and methods
- **JNI glue**: `jni/jni_glue.c` - C code for JNI interface (shared with Kotlin)

### Configuration

Java bindings currently reuse the Kotlin configuration in `boltffi.toml`:

```toml
[targets.android]
enabled = true

[targets.android.kotlin]
package = "com.example.mylib"
output = "android-bindings/src/main/java"
module_name = "MyLib"
library_name = "mylib"
```

## Implementation Details

### Type Mappings

Rust types are mapped to Java types as follows:

| Rust Type | Java Type |
|-----------|-----------|
| `bool` | `boolean` |
| `i8`, `u8` | `byte` |
| `i16`, `u16` | `short` |
| `i32`, `u32` | `int` |
| `i64`, `u64`, `isize`, `usize` | `long` |
| `f32` | `float` |
| `f64` | `double` |
| `String` | `String` |
| `Vec<T>` | Arrays or `List<T>` |

### Naming Conventions

- **Classes/Enums**: `snake_case` → `PascalCase` (e.g., `user_profile` → `UserProfile`)
- **Methods/Fields**: `snake_case` → `camelCase` (e.g., `get_user_name` → `getUserName`)
- **Constants**: `snake_case` → `SCREAMING_SNAKE_CASE` (e.g., `max_size` → `MAX_SIZE`)

### Features

The Java backend supports generating:
- ✅ Enums (basic C-style enums)
- ✅ Records (data classes)
- ✅ Functions (static methods)
- ✅ Classes with methods
- ✅ Factory methods (static factory pattern)
- ✅ JNI glue code (shared with Kotlin)
- 🚧 Async functions (returns `CompletableFuture<T>`)
- 🚧 Streams (implementation pending)
- 🚧 Callbacks (implementation pending)

## Future Enhancements

Potential improvements for the Java bindings:

1. **Complete lowerer implementation** - Currently returns a minimal module; needs full IR → Java conversion
2. **Sealed classes support** - For sum types/enums with data
3. **Callback support** - Functional interfaces for Rust callbacks
4. **Stream support** - Java `Stream` or reactive patterns
5. **Async/await support** - Better integration with `CompletableFuture`
6. **Separate Java config** - Independent configuration from Kotlin if needed
7. **Android-specific optimizations** - Parcelable support, etc.
8. **Documentation generation** - JavaDoc from Rust doc comments

## Example

Given a Rust definition:

```rust
#[boltffi::export]
pub struct UserProfile {
    pub name: String,
    pub age: u32,
}

#[boltffi::export]
pub fn create_user(name: String, age: u32) -> UserProfile {
    UserProfile { name, age }
}
```

The Java bindings will generate:

```java
package com.example.mylib;

public class MyLib {
    static {
        System.loadLibrary("mylib");
    }

    public static class UserProfile {
        public String name;
        public int age;

        public UserProfile(String name, int age) {
            this.name = name;
            this.age = age;
        }
    }

    public static UserProfile createUser(String name, int age) {
        // JNI implementation
    }

    private static native /* JNI declarations */;
}
```

## Testing

To test Java bindings:

1. Generate bindings: `boltffi generate java`
2. Build your Java project with the generated code
3. Ensure the native library is loaded properly
4. Call the generated Java methods

## Notes

- Java bindings share the same JNI glue code as Kotlin bindings
- The implementation is currently a foundation; full feature parity with Kotlin is pending
- Configuration follows the Android Kotlin settings for simplicity
- The template generates a single class containing all bindings

---

For questions or issues, please refer to the main BoltFFI documentation or open an issue.
