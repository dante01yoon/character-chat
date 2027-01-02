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

/// The picture viewer and the picture settings open over a story, whose choices must not be pressed through them.
#[test]
fn a_number_presses_a_choice_on_the_screen_but_not_behind_an_open_window() {
    let page = std::fs::read_to_string("ui/index.html").unwrap().replace("\r\n", "\n");
    let cut = |from: &str, to: &str| { let i = page.find(from).unwrap(); &page[i..i + page[i..].find(to).unwrap() + to.len()] };
    let (choices, keys) = (cut("function choices() {", "\n}\n"), cut("addEventListener(\"keydown\"", "\n});\n"));
    let setup = r##"
        let press, did, open, tag, settling, session;
        const busy = false, cut = null, pending = null, t = x => x, leave = () => did.push("leave"), send = x => did.push(x);
        const el = (_, cls = "", text = "") => ({ cls: cls.split(" "), text, style: {}, kids: [], append(...xs) { this.kids.push(...xs); }, replaceChildren(...xs) { this.kids = xs; }, click() { if (!this.disabled) { did.push("click"); this.onclick(); } } });
        const box = el(), $ = id => id === "choices" ? box : { hidden: false }, addEventListener = (_, f) => (press = f);
        const document = {
            get activeElement() { return { tagName: tag }; },
            querySelector: s => s === "dialog[open]" && open ? {} : null,
            querySelectorAll: s => s === "#choices .pick > .btn" ? box.kids.filter(x => x.cls.includes("pick")).flatMap(x => x.kids.filter(k => k.cls.includes("btn"))) : [],
        };
    "##;
    let check = r#"
        const after = (key, now = {}) => {
            did = []; ({ open = false, tag = "BODY", settling = false } = now); session = { ended: now.ended, choices: ["(a) A", "b", "c"] };
            choices(); press({ key, repeat: now.repeat, preventDefault() {} }); return did.join();
        };
        const got = [after("1"), after("3"), after("4"), after("1", { open: true }), after("1", { ended: true }), after("1", { settling: true }), after("1", { tag: "TEXTAREA" }), after("1", { repeat: true })].join("|");
        if (got !== "click,(a) A|click,c||||||") { console.error(got); process.exit(1); }
    "#;
    let out = match Command::new("node").args(["-e", &format!("{setup}{choices}{keys}{check}")]).output() {
        Ok(out) => out,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::env::var_os("CI").is_none() => return eprintln!("skipped: Node isn't installed"),
        Err(e) => panic!("{e}"),
    };
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
