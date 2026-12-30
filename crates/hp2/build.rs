//! The movie codec and the sound chip's ADPCM are the old tool's own C (codec/hp2codec.c).
fn main() {
    println!("cargo:rerun-if-changed=codec/hp2codec.c");
    cc::Build::new().file("codec/hp2codec.c").opt_level(2).warnings(false).compile("hp2codec");
}
