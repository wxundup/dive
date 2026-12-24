//! Conditions that are about a number: which number in the window is meant, and when it has passed its limit.
use dive_core::meter::{Limit, Meter};
use dive_core::quiet::{news, popped_up, says_yes, turned_up};

const PAGE: &str = "Title: Live | Today - Thorium\ntext \"£32\"\ntext \"Highest: collector_77\"\ntext \"1:25\"\nedit \"Your bid £\"\nbutton \"Place bid\"\ntext \"£139.11\"\ntext \"You hold 40 shares\"\nbutton \"Sell all\"\ntext \"0 popped\"\nbutton \"Close\" #2\nText in document \"Live | Today\":\nLive View  Quarterly report export Start export   Not started Courier slots appear now and then, for a moment each.  Lot 14: brass desk lamp £32 Highest: collector_77 Closes in 1:25 Your bid £   Place bid    MRLW shares £139.11 You hold 40 shares Sell all  Balloons 0 popped";

#[test]
fn reads_the_limit() {
    for (said, value, up, passed, not) in [
        ("the MRLW share price goes over £150", 150.0, true, 150.01, 150.0), ("the ticket price drops below $1,200", 1200.0, false, 1199.0, 1200.0), ("the upload reaches 100%", 100.0, true, 100.0, 99.9),
        ("the price falls to 20 quid", 20.0, false, 20.0, 20.5), ("Bitcoin is above 95k", 95000.0, true, 95001.0, 95000.0), ("the temperature is under 0,5", 0.5, false, 0.4, 0.5), ("the score is at least 12.", 12.0, true, 12.0, 11.0),
    ] {
        let l = Limit::of(said).unwrap_or_else(|| panic!("{said}"));
        assert_eq!((l.value, l.up, l.passed(passed), l.passed(not)), (value, up, true, false), "{said}");
    }
    for said in ["the export is finished", "Sam answers", "it goes over", "it is between over 5 and under 10", "the game is over", "the price goes over $150 and the market is open", "the price is not over 150", "it stays above 150 for ten minutes", "the price goes over 150 for the second time", "the price goes over 150 if it is before noon"] { assert_eq!(Limit::of(said), None, "{said}") }
}
#[test]
fn follows_the_number_they_mean() {
    let price = |p: &str| PAGE.replace("£139.11", p).replace("£32", "£151").replace("1:25", "0:51");
    for (condition, now) in [("the MRLW share price goes over £150", "£139.60"), ("the MRLW share price goes over £150", ""), ("the price is over £150", "£139.11"), ("the shares pass 150", "139.11"), ("it goes over £150", "£139")] {
        let m = Meter::find(condition, now, PAGE).unwrap_or_else(|| panic!("{condition}, {now}"));
        for (shown, value, passed) in [("£149.99", 149.99, false), ("£98", 98.0, false), ("£150.02", 150.02, true), ("£1,150.02", 1150.02, true)] {
            assert_eq!((m.read(&price(shown)), m.passed(value)), (Some(value), passed), "{condition}, {now}, {shown}");
        }
        assert_eq!(m.read("Title: Live\ntext \"Sold\""), None);
    }
}
#[test]
fn is_no_guess() {
    for (condition, now) in [("the price goes over £150", ""), ("the lamp and the shares are over £150", ""), ("the lamp goes over £30", "£32"), ("the shares go over £150", "£90"), ("the export is done", "0%"), ("something passes 50", "")] {
        assert!(Meter::find(condition, now, PAGE).is_none(), "{condition}, {now}");
    }
    // the same number twice, in rows that differ by their names
    let table = "row \"Anna | 0%\"\nrow \"Ben | 0%\"\nrow \"Cleo | 4%\"";
    let m = Meter::find("Ben's upload reaches 100%", "0%", table).unwrap();
    assert_eq!(m.read("row \"Anna | 100%\"\nrow \"Ben | 3%\"\nrow \"Cleo | 9%\""), Some(3.0));
    assert!(Meter::find("the upload reaches 100%", "0%", table).is_none());
}
#[test]
fn a_button_that_pops_up() {
    let (then, shows) = ("click the courier delivery slot button", ["courier".to_string(), "slot".into()]);
    let with = |b: &str| format!("{PAGE}\n{b}");
    assert_eq!(popped_up(then, &shows, PAGE, &with("button \"Claim 14:00 slot\"")).as_deref(), Some("Claim 14:00 slot"));
    for (old, now) in [(PAGE.to_string(), with("button \"Accept cookies\"")), (with("button \"Claim slot\""), with("button \"Claim slot\"")), (PAGE.into(), with("text \"No slot\"")), (PAGE.into(), with("button \"Slot 1\"\nbutton \"Slot help\""))] {
        assert_eq!(popped_up(then, &shows, &old, &now), None, "{now}");
    }
}
#[test]
fn a_sign_has_to_be_new() {
    let words = |s: &str| s.to_lowercase().split_whitespace().map(String::from).collect::<Vec<_>>();
    // the price in the text of the page changed, the button was there all along
    assert!(news(&words("Sell all"), PAGE, &PAGE.replace("139.11", "141.02")).is_empty());
    assert!(news(&words("Sell all"), "button \"Sell all at £139\"", "button \"Sell all at £140\"").is_empty());
    assert_eq!(news(&words("Claim"), PAGE, &format!("{PAGE}\nbutton \"Claim slot\"")), ["button \"Claim slot\""]);
    assert_eq!(news(&words("finished"), "text \"Working 40%\"\nText in document \"X\": Working 40%", "text \"Finished\"\nText in document \"X\": Finished").len(), 2);
    assert_eq!(news(&words("100%"), "text \"99%\"", "text \"100%\""), ["text \"100%\""]);
    assert_eq!(news(&words("finished"), "text \"May finished yesterday\"", "text \"June finished\""), ["text \"June finished\""]);
}

#[test]
fn a_button_can_be_what_was_to_appear() {
    let old = "button \"Place bid\"\ntext \"Courier slots appear now and then\"\nbutton \"Reply\"";
    let with = |l: &str| format!("{old}\n{l}");
    for (condition, line) in [("a courier delivery slot appears", "button \"Claim delivery slot\""), ("a courier delivery slot appears in the Courier slots area", "button \"Claim delivery slot\""), ("a courier delivery slot appears under the quarterly report export", "button \"Claim delivery slot\""), ("the download link shows up on the page", "link \"Download report\"")] {
        assert!(turned_up(condition, old, &with(line)), "{condition}");
    }
    for (condition, line) in [("a courier delivery slot appears", "button \"Delivery address\""), ("a courier delivery slot appears", "text \"The next delivery slot is not there yet\""), ("a reply from Mira appears", "button \"Reply to Jonas\""), ("a courier delivery slot appears", "button \"Place bid\""), ("it is there", "button \"OK\"")] {
        assert!(!turned_up(condition, old, &with(line)), "{condition} / {line}");
    }
}
#[test]
fn a_verdict_counts_wherever_it_stands() {
    for t in ["\"No. 4 is finished\" => yes", "Ready to download => **yes**", "yes", "Yes.", "The button is greyed out and it says \"Ready to download\", which fits.\n\nyes", "**Yes**"] { assert!(says_yes(t), "{t}") }
    for t in ["\"Yes, at eight\" => no", "nothing => no", "no", "No, yes would be wrong", "It says \"Exporting\", so not yet.\n\nno", "", "I cannot tell"] { assert!(!says_yes(t), "{t}") }
}
