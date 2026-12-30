//! Chinese and Japanese write a name tag with a wide colon.
mod common;
use common::*;
use storyajar::turn::trim;

#[test]
fn a_name_tag_with_a_wide_colon_is_cut_off_like_one_with_a_narrow_colon() {
    let g = game(vec![]);
    for c in [':', '：'] {
        assert_eq!(trim(&g, Some("moonsun"), &format!("Moonsun{c}Fine.\nJay{c}Me too!")), "Fine.");
        assert_eq!(trim(&g, Some("moonsun"), &format!("Moonsun{c} (smiles)\nFine.\n Player{c}ok")), "(smiles)\nFine.");
    }
}
#[test]
fn a_wide_colon_that_is_no_name_tag_stays() {
    let g = game(vec![]);
    for text in ["只有一件事：别走。\n时间：明天。", "Jay说：“走吧。”", "Jay(smiles) | (waves) “走吧：现在。”\nMoonsun | “好。”"] {
        for who in [Some("moonsun"), None] { assert_eq!(trim(&g, who, text), text); }
    }
}
#[test]
fn the_narrator_can_show_a_letter_that_opens_with_a_name_and_a_wide_colon() {
    let text = "信上写着：\nJay：\n见信好。\n她把信折了起来。";
    assert_eq!(trim(&game(vec![]), None, text), text);
}
