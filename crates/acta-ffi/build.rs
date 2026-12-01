fn main() -> Result<(), cbindgen::Error> {
    cbindgen::generate(env!("CARGO_MANIFEST_DIR"))?
        .write_to_file(concat!(env!("CARGO_MANIFEST_DIR"), "/include/acta_ffi.h"));
    Ok(())
}
