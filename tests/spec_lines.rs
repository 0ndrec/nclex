//! Programs and lines (lexical specification, section 1).

use nclex::text::lines;

fn split(source: &str) -> Vec<(&str, &str)> {
    lines(source)
        .map(|line| (line.content(), line.terminator()))
        .collect()
}

#[test]
fn l_1_1_lines_keep_their_terminators() {
    assert_eq!(split("a"), [("a", "")]);
    assert_eq!(split("a\n"), [("a", "\n")]);
    assert_eq!(split("a\r\nb\r"), [("a", "\r\n"), ("b", "\r")]);
    assert_eq!(split("a\rb"), [("a", "\r"), ("b", "")]);
    assert_eq!(
        split("N1\nN2\r\nN3"),
        [("N1", "\n"), ("N2", "\r\n"), ("N3", "")]
    );
}

#[test]
fn l_1_1_crlf_is_tried_first() {
    assert_eq!(split("\r\r\n"), [("", "\r"), ("", "\r\n")]);
    assert_eq!(split("\n\r"), [("", "\n"), ("", "\r")]);
    assert_eq!(split("a\r\n\n"), [("a", "\r\n"), ("", "\n")]);
}

#[test]
fn l_1_2_empty_input_is_one_empty_line() {
    assert_eq!(split(""), [("", "")]);
}

#[test]
fn l_1_2_no_extra_line_after_a_final_terminator() {
    assert_eq!(split("\n\n"), [("", "\n"), ("", "\n")]);
    assert_eq!(split("a\n"), [("a", "\n")]);
}

#[test]
fn l_1_3_lines_join_to_the_input() {
    for source in [
        "",
        "a",
        "\n",
        "\r",
        "\r\n",
        "%\r\nO1000\r\nN10 G0 X1\rN20\n\nM30\r\n%",
        "x\u{00e9}\n\u{4e2d}\r\n",
    ] {
        let joined: String = lines(source).map(|line| line.text()).collect();
        assert_eq!(joined, source);
    }
}

#[test]
fn lines_know_where_they_start() {
    let source = "G0\r\nX1\nY2";
    let starts: Vec<usize> = lines(source).map(|line| line.start()).collect();
    assert_eq!(starts, [0, 4, 7]);
    for line in lines(source) {
        assert_eq!(&source[line.start()..line.end()], line.text());
    }
}
