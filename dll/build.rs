// The game imports the Glide functions by their decorated names (_grGlideInit@0).
fn main() {
    println!("cargo:rerun-if-changed=src/glide.rs");
    let text = std::fs::read_to_string("src/glide.rs").unwrap();
    for f in text.split("extern \"system\" fn ").skip(1) {
        let name = f.split('(').next().unwrap();
        let args = f.split_once('(').unwrap().1.split(')').next().unwrap();
        let bytes = args.split(',').filter(|a| a.contains(':')).count() * 4;
        println!("cargo:rustc-cdylib-link-arg=/EXPORT:_{name}@{bytes}=_{name}@{bytes}");
    }
}
