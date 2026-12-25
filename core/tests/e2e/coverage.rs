//! キーワードの網羅チェック。
//!
//! 実装済みのコマンド・関数・演算子が、E2E のプログラム・シナリオで打つコマンド・
//! `samples/` のどこかで少なくとも 1 回使われていることを確かめる。新しい予約語を
//! 足したのに E2E で動かしていなければ、ここで気付ける。

use std::collections::BTreeSet;

use ichigocrate_core::tokens::{keywords_in_line, N_TOKEN, N_TOKEN_OFFSET, TOKENS};

use crate::editor_flow;

/// 網羅の対象にするプログラム。
const PROGRAMS: [&str; 8] = [
    include_str!("programs/star_catch.bas"),
    include_str!("programs/tug.bas"),
    include_str!("programs/memory.bas"),
    include_str!("programs/maze.bas"),
    include_str!("programs/lamps.bas"),
    include_str!("programs/selftest1.bas"),
    include_str!("programs/selftest2.bas"),
    // ネット対戦 (GET / POST / NET) は core/tests/samples.rs が動かしている
    include_str!("../../../samples/net-oxo.bas"),
];

/// 網羅から外す予約語と、その理由 (今は無い。足すときは理由を書く)。
const EXCLUDED: &[(&str, &str)] = &[];

/// トークン表の i 番目の予約語の文字列。
fn keyword_names() -> Vec<String> {
    let mut names = Vec::with_capacity(N_TOKEN);
    let mut p = 0;
    for _ in 0..N_TOKEN {
        let len = TOKENS[p] as usize;
        names.push(String::from_utf8_lossy(&TOKENS[p + 1..p + len]).into_owned());
        p += len;
    }
    names
}

#[test]
fn every_implemented_keyword_is_exercised() {
    let mut used = BTreeSet::new();
    let typed = editor_flow::typed();
    let lines = PROGRAMS
        .iter()
        .flat_map(|src| src.lines())
        .chain(typed.iter().copied());
    for line in lines {
        used.extend(keywords_in_line(line.as_bytes()));
    }

    let names = keyword_names();
    for (name, _) in EXCLUDED {
        assert!(
            names.iter().any(|n| n == name),
            "除外一覧に無い予約語: {name}"
        );
    }
    let missing: Vec<&str> = names
        .iter()
        .enumerate()
        .filter(|&(i, _)| !used.contains(&(i as u16 + N_TOKEN_OFFSET)))
        .map(|(_, n)| n.as_str())
        .filter(|n| !EXCLUDED.iter().any(|(e, _)| e == n))
        .collect();
    assert!(
        missing.is_empty(),
        "E2E で使われていない予約語: {missing:?}"
    );
}
