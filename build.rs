fn main() {
    // the name Windows shows, for example in Task Manager
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional().unwrap();
}
