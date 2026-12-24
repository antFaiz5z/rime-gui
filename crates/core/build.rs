use std::{env, fs, path::PathBuf};

// 编译时只提取目录数据，发行物不包含 HTML 界面代码。
fn json_literal<'a>(source: &'a str, declaration: &str) -> &'a str {
    let start = source.find(declaration).expect("设计稿缺少字段目录声明") + declaration.len();
    let tail = source[start..].trim_start();
    let mut depth = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (offset, character) in tail.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                quoted = false;
            }
            continue;
        }
        match character {
            '"' => quoted = true,
            '[' | '{' => depth += 1,
            ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return &tail[..offset + 1];
                }
            }
            _ => {}
        }
    }
    panic!("设计稿目录 JSON 未闭合")
}

fn main() {
    let source_path = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("../../docs/design/index.html");
    println!("cargo:rerun-if-changed={}", source_path.display());
    let source = fs::read_to_string(source_path).expect("无法读取字段目录");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for (name, declaration) in [
        ("settings-catalog.json", "const catalog = "),
        ("settings-options.json", "const valueGuides = "),
    ] {
        fs::write(output.join(name), json_literal(&source, declaration))
            .expect("无法生成内置字段目录");
    }
}
