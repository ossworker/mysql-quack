fn main() {
    // Compile C++ StorageExtension shim
    // This C++ code links against DuckDB's internal C++ symbols,
    // which are resolved at runtime when the extension is loaded.
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .warnings(false)
        .include("cpp/include")
        .file("cpp/src/quack_storage_extension.cpp")
        .file("cpp/src/quack_catalog.cpp")
        .file("cpp/src/quack_schema_entry.cpp")
        .file("cpp/src/quack_table_entry.cpp")
        .file("cpp/src/quack_transaction_manager.cpp")
        .file("cpp/src/quack_register.cpp")
        // Allow undefined symbols - they'll be resolved when DuckDB loads the extension
        .flag_if_supported("-undefined,dynamic_lookup")
        .flag_if_supported("-Wl,-undefined,dynamic_lookup")
        // Suppress warnings from DuckDB headers
        .flag_if_supported("-Wno-everything")
        .compile("quack_cpp");

    // Tell cargo to rerun if C++ files change
    println!("cargo:rerun-if-changed=cpp/src");
    println!("cargo:rerun-if-changed=cpp/include");

    // Allow unresolved symbols in the final cdylib — DuckDB internal C++ symbols
    // (Catalog, SchemaCatalogEntry, StorageExtension::Register, etc.) are exported
    // by the DuckDB binary and resolved at runtime when the extension is loaded.
    println!("cargo:rustc-link-arg=-Wl,-undefined,dynamic_lookup");
}
