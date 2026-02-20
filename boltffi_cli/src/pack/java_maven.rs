use std::path::PathBuf;

use boltffi_bindgen::JavaBackend;

use crate::config::Config;
use crate::error::{CliError, Result};

pub struct JavaMavenPackager<'a> {
    config: &'a Config,
    backend: JavaBackend,
    output_dir: PathBuf,
}

impl<'a> JavaMavenPackager<'a> {
    pub fn new(config: &'a Config, backend: JavaBackend) -> Self {
        Self {
            config,
            backend,
            output_dir: config.maven_java_maven_output(),
        }
    }

    pub fn package(&self) -> Result<PathBuf> {
        let src_java = self.output_dir.join("src").join("main").join("java");
        let src_c = self.output_dir.join("src").join("main").join("c");
        let test_java = self.output_dir.join("src").join("test").join("java");
        let pom_path = self.output_dir.join("pom.xml");

        std::fs::create_dir_all(&src_java).map_err(|source| CliError::CreateDirectoryFailed {
            path: src_java.clone(),
            source,
        })?;
        std::fs::create_dir_all(&src_c).map_err(|source| CliError::CreateDirectoryFailed {
            path: src_c.clone(),
            source,
        })?;
        std::fs::create_dir_all(&test_java).map_err(|source| CliError::CreateDirectoryFailed {
            path: test_java.clone(),
            source,
        })?;

        let pom = self.render_pom();
        std::fs::write(&pom_path, pom).map_err(|source| CliError::WriteFailed {
            path: pom_path.clone(),
            source,
        })?;

        // Generate test file
        self.generate_test_file(&test_java)?;

        Ok(pom_path)
    }

    fn render_pom(&self) -> String {
        let group_id = escape_xml(&self.config.maven_package());
        let artifact_id = escape_xml(&artifact_id_from_library(self.config.library_name()));
        let version = escape_xml(
            &self
                .config
                .package_version()
                .unwrap_or_else(|| "0.1.0".to_string()),
        );
        let name = escape_xml(&self.config.maven_module_name());
        let description = self
            .config
            .package
            .description
            .as_deref()
            .map(escape_xml);
        let repository = self
            .config
            .package_repository()
            .as_deref()
            .map(escape_xml);
        let license = self
            .config
            .package_license()
            .as_deref()
            .map(escape_xml);
        let java_release = match self.backend {
            JavaBackend::FFM => "22",
            JavaBackend::JNI => "17",
        };

        let mut pom = String::new();
        pom.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        pom.push_str("<project xmlns=\"http://maven.apache.org/POM/4.0.0\"\n");
        pom.push_str("         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"\n");
        pom.push_str("         xsi:schemaLocation=\"http://maven.apache.org/POM/4.0.0 ");
        pom.push_str("http://maven.apache.org/xsd/maven-4.0.0.xsd\">\n");
        pom.push_str("  <modelVersion>4.0.0</modelVersion>\n");
        pom.push_str(&format!("  <groupId>{}</groupId>\n", group_id));
        pom.push_str(&format!("  <artifactId>{}</artifactId>\n", artifact_id));
        pom.push_str(&format!("  <version>{}</version>\n", version));
        pom.push_str(&format!("  <name>{}</name>\n", name));

        if let Some(description) = description {
            pom.push_str(&format!("  <description>{}</description>\n", description));
        }

        if let Some(repository) = repository {
            pom.push_str(&format!("  <url>{}</url>\n", repository));
        }

        if let Some(license) = license {
            pom.push_str("  <licenses>\n");
            pom.push_str("    <license>\n");
            pom.push_str(&format!("      <name>{}</name>\n", license));
            pom.push_str("    </license>\n");
            pom.push_str("  </licenses>\n");
        }

        pom.push_str("  <properties>\n");
        pom.push_str("    <project.build.sourceEncoding>UTF-8</project.build.sourceEncoding>\n");
        pom.push_str(&format!(
            "    <maven.compiler.release>{}</maven.compiler.release>\n",
            java_release
        ));
        pom.push_str("    <junit.version>5.10.0</junit.version>\n");
        pom.push_str("  </properties>\n");

        pom.push_str("  \n");
        pom.push_str("  <dependencies>\n");
        pom.push_str("    <!-- JUnit 5 for testing -->\n");
        pom.push_str("    <dependency>\n");
        pom.push_str("      <groupId>org.junit.jupiter</groupId>\n");
        pom.push_str("      <artifactId>junit-jupiter-api</artifactId>\n");
        pom.push_str("      <version>${junit.version}</version>\n");
        pom.push_str("      <scope>test</scope>\n");
        pom.push_str("    </dependency>\n");
        pom.push_str("    <dependency>\n");
        pom.push_str("      <groupId>org.junit.jupiter</groupId>\n");
        pom.push_str("      <artifactId>junit-jupiter-engine</artifactId>\n");
        pom.push_str("      <version>${junit.version}</version>\n");
        pom.push_str("      <scope>test</scope>\n");
        pom.push_str("    </dependency>\n");
        pom.push_str("    <dependency>\n");
        pom.push_str("      <groupId>org.junit.jupiter</groupId>\n");
        pom.push_str("      <artifactId>junit-jupiter-params</artifactId>\n");
        pom.push_str("      <version>${junit.version}</version>\n");
        pom.push_str("      <scope>test</scope>\n");
        pom.push_str("    </dependency>\n");
        pom.push_str("  </dependencies>\n");

        pom.push_str("  \n");
        pom.push_str("  <build>\n");
        pom.push_str("    <plugins>\n");
        pom.push_str("      <plugin>\n");
        pom.push_str("        <groupId>org.apache.maven.plugins</groupId>\n");
        pom.push_str("        <artifactId>maven-surefire-plugin</artifactId>\n");
        pom.push_str("        <version>3.1.2</version>\n");
        if matches!(self.backend, JavaBackend::FFM) {
            // FFM API requires --enable-native-access at runtime (Java 22+).
            pom.push_str("        <configuration>\n");
            pom.push_str("          <argLine>--enable-native-access=ALL-UNNAMED</argLine>\n");
            pom.push_str("        </configuration>\n");
        }
        pom.push_str("      </plugin>\n");
        pom.push_str("    </plugins>\n");
        pom.push_str("  </build>\n");

        pom.push_str("</project>\n");

        pom
    }

    fn render_test(&self, main_class: &str, package: &str) -> String {
        let class_name = format!("{}Test", main_class);
        let fqcn = format!("{}.{}", package, main_class);
        let test_backend = match self.backend {
            JavaBackend::FFM => "FFM (Foreign Function & Memory API)",
            JavaBackend::JNI => "JNI (Java Native Interface)",
        };
        let bundle_note = if self.config.maven_bundle_native() {
            "the bundled native library resource inside the JAR"
        } else {
            "the native library on the system library path"
        };

        let mut test = String::new();
        test.push_str(&format!("package {};\n", package));
        test.push_str("\n");
        test.push_str("import org.junit.jupiter.api.Test;\n");
        test.push_str("import org.junit.jupiter.api.DisplayName;\n");
        test.push_str("\n");
        test.push_str("import static org.junit.jupiter.api.Assertions.assertDoesNotThrow;\n");
        test.push_str("\n");
        test.push_str("/**\n");
        test.push_str(&format!(" * Smoke tests for {} native library loading.\n", main_class));
        test.push_str(" *\n");
        test.push_str(&format!(
            " * Verifies that the native library is correctly loaded at runtime via {} ({}).\n",
            test_backend,
            self.backend_name()
        ));
        test.push_str(&format!(" * NativeLoader will attempt to load {} first,\n", bundle_note));
        test.push_str(" * falling back to {@link System#loadLibrary} if not found.\n");
        test.push_str(" *\n");
        test.push_str(" * <p>Add your own function-level tests below once the library is loaded.\n");
        test.push_str(" */\n");
        test.push_str(&format!("@DisplayName(\"{} Library Tests\")\n", main_class));
        test.push_str(&format!("public class {} {{\n", class_name));
        test.push_str("\n");
        test.push_str("    @Test\n");
        test.push_str("    @DisplayName(\"Native library loads via NativeLoader (resource or system path)\")\n");
        test.push_str("    void testLibraryLoads() {\n");
        test.push_str("        // Class.forName() triggers static initialization, running the static block\n");
        test.push_str("        // that calls NativeLoader.load(). Fails with ExceptionInInitializerError /\n");
        test.push_str("        // UnsatisfiedLinkError if the native library cannot be found.\n");
        test.push_str("        assertDoesNotThrow(\n");
        test.push_str(&format!("            () -> Class.forName(\"{}\"),\n", fqcn));
        test.push_str("            \"Native library should load without errors\"\n");
        test.push_str("        );\n");
        test.push_str("    }\n");
        test.push_str("}\n");

        test
    }

    fn backend_name(&self) -> &str {
        match self.backend {
            JavaBackend::FFM => "FFM",
            JavaBackend::JNI => "JNI",
        }
    }

    fn generate_test_file(&self, test_java_dir: &std::path::Path) -> Result<()> {
        let package = self.config.maven_package();
        let module_name = self.config.maven_module_name();
        let main_class = to_java_class_name(&module_name);

        // Create package directory structure
        let package_dir = test_java_dir.join(package.replace('.', "/"));
        std::fs::create_dir_all(&package_dir).map_err(|source| CliError::CreateDirectoryFailed {
            path: package_dir.clone(),
            source,
        })?;

        // Generate test file
        let test_content = self.render_test(&main_class, &package);
        let test_file_path = package_dir.join(format!("{}Test.java", main_class));
        
        std::fs::write(&test_file_path, test_content).map_err(|source| CliError::WriteFailed {
            path: test_file_path,
            source,
        })?;

        Ok(())
    }
}

fn artifact_id_from_library(name: &str) -> String {
    name.replace('_', "-")
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn to_java_class_name(module_name: &str) -> String {
    // Convert "java-ffm" -> "JavaFfm", "java_jni" -> "JavaJni"
    module_name
        .split(|c| c == '-' || c == '_')
        .map(|part| {
            if part.is_empty() {
                String::new()
            } else {
                let mut chars = part.chars();
                let first = chars.next().unwrap().to_uppercase().to_string();
                first + chars.as_str()
            }
        })
        .collect()
}
