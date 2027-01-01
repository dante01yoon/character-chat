use std::process::Command;

/// Runs `pieces` of the bundled page. It is plain JavaScript, so it needs Node, which every runner of the tests has.
#[test]
fn speech_is_cut_only_where_an_action_is_marked_and_no_word_is_lost() {
    let page = std::fs::read_to_string("ui/index.html").unwrap().replace("\r\n", "\n");
    let from = page.find("function pieces(").unwrap();
    let pieces = &page[from..from + page[from..].find("\n}\n").unwrap() + 3];
    let check = r#"
        const show = text => pieces(text).map(([does, x]) => does ? `<${x}>` : x.trim()).join("|");
        const bad = [
            ['"Fine."', '"Fine."'],
            ['Fine.', 'Fine.'],
            ['(turns a page) "Fine."', '<turns a page>|"Fine."'],
            ['"(turns a page) Fine."', '<turns a page>|"Fine."'],
            ['"Fine. (turns a page) Go on."', '"Fine.|<turns a page>|Go on."'],
            ['"Fine. (turns a page)"', '"Fine."|<turns a page>'],
            ['"Fine." (turns a page)', '"Fine."|<turns a page>'],
            ['(turns a page)', '<turns a page>'],
            ['（ページをめくる）「いいよ。」', '<ページをめくる>|「いいよ。」'],
            ['「いいよ。（笑う）じゃあ。」', '「いいよ。|<笑う>|じゃあ。」'],
            ['(turns a page (slowly)) "Fine."', '<turns a page (slowly)>|"Fine."'],
            ['"I land at Orly(ORY) at nine."', '"I land at Orly(ORY) at nine."'],
            ['"『혈영보(血影步)』야."', '"『혈영보(血影步)』야."'],
            ['(turns a pa', '<(turns a pa>'],
            ['"Fine. (turns a pa', '"Fine.|<(turns a pa>'],
            ['(turns a page "Fine."', '(turns a page "Fine."'],
            ['"Fine. :)"', '"Fine. :)"'],
            ['"Fine ()"', '"Fine ()"'],
        ].filter(([text, want]) => show(text) !== want).map(([text, want]) => `${text}\n  want ${want}\n  got  ${show(text)}`);
        if (bad.length) { console.error(bad.join("\n")); process.exit(1); }
    "#;
    let out = match Command::new("node").args(["-e", &format!("{pieces}{check}")]).output() {
        Ok(out) => out,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::env::var_os("CI").is_none() => return eprintln!("skipped: Node isn't installed"),
        Err(e) => panic!("{e}"),
    };
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// A second element with the same id is never found, and what somebody types into it is lost.
#[test]
fn every_id_of_the_page_is_there_once() {
    let page = std::fs::read_to_string("ui/index.html").unwrap();
    let mut seen = std::collections::HashSet::new();
    let twice: Vec<&str> = page.split(" id=\"").skip(1).filter_map(|x| x.split('"').next()).filter(|x| !seen.insert(*x)).collect();
    assert!(twice.is_empty(), "{twice:?}");
}
