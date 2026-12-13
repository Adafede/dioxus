// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smellfish-rs project

use crate::svg::{is_safe_svg, sanitize_svg};

#[test]
fn accepts_plain_and_xml_prefixed_svg_and_rejects_active_payloads() {
    assert!(
        is_safe_svg(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0" opacity="0.5"/></svg>"#
        ),
        "plain SVG markup must pass"
    );
    assert!(
        is_safe_svg(
            r#"<?xml version="1.0" encoding="UTF-8"?><svg xmlns="http://www.w3.org/2000/svg"></svg>"#
        ),
        "XML declaration before <svg> must pass"
    );
    assert!(
        !is_safe_svg(r"<svg><script>alert(1)</script></svg>"),
        "script blocked"
    );
    assert!(
        !is_safe_svg(r#"<svg ONLOAD="alert(1)"></svg>"#),
        "onload blocked"
    );
    assert!(
        !is_safe_svg(r#"<svg onload = "alert(1)"></svg>"#),
        "spaced onload blocked"
    );
    assert!(
        !is_safe_svg(r#"<svg><a href="javascript:alert(1)">x</a></svg>"#),
        "javascript: blocked"
    );
    assert!(
        !is_safe_svg(r#"<svg><a href="data:text/html,hi">x</a></svg>"#),
        "data:text/html blocked"
    );
    assert!(
        !is_safe_svg(r"<svg><foreignObject><body/></foreignObject></svg>"),
        "foreignObject blocked"
    );
    assert!(!is_safe_svg(r"<svg><path d='M0 0'"), "unclosed tag blocked");
    assert!(!is_safe_svg(r"<svgfoo></svg>"), "svg tag boundary enforced");
    assert!(
        !is_safe_svg(r#"<svg><animate onbegin="alert(1)"/></svg>"#),
        "animate blocked"
    );
    assert!(
        !is_safe_svg("<svg><a href=\"java\nscript:alert(1)\">x</a></svg>"),
        "control-char obfuscated script blocked"
    );

    assert!(
        sanitize_svg(Some("<svg></svg>".to_string())).is_some(),
        "safe SVG kept"
    );
    assert!(
        sanitize_svg(Some("<svg><script/></svg>".to_string())).is_none(),
        "unsafe SVG dropped"
    );
    assert!(
        is_safe_svg(r#"<svg data_onclick="ok" data-onload="ok"></svg>"#),
        "underscore/hyphen attributes prefixed before `on` must remain allowed"
    );
    assert!(
        !is_safe_svg(r#"<svg a=">" onload="alert(1)"></svg>"#),
        "quoted `>` inside attribute must not hide trailing event handlers"
    );
    assert!(
        !is_safe_svg(r#"<svg></svg><img a=">" onerror="alert(1)"></svg>"#),
        "trailing markup after closing </svg> must be rejected"
    );
    assert!(
        !is_safe_svg(r#"<svg><a href="&#106;avascript:alert(1)">x</a></svg>"#),
        "entity-encoded href schemes and anchor elements must be rejected"
    );
    assert!(
        !is_safe_svg(r#"<svg><use href="data:image/svg+xml;base64,PHN2Zz4="/></svg>"#),
        "external/data <use> elements must be rejected"
    );
    assert!(
        !is_safe_svg(r"<svg><style>body { color: red; }</style></svg>"),
        "<style> injection must be rejected"
    );
    assert!(
        !is_safe_svg("<svg on\0load=\"alert(1)\"></svg>"),
        "control-char obfuscated event handlers must be rejected"
    );
}

#[test]
fn svg_parser_and_attribute_edge_cases_enforce_allowlist() {
    assert!(
        !is_safe_svg("<svg>   "),
        "unclosed <svg> with trailing whitespace must be rejected"
    );
    assert!(
        !is_safe_svg("<svg></svg>trailing"),
        "trailing non-whitespace text after closing </svg> must be rejected"
    );
    assert!(
        !is_safe_svg("<svg><g <rect/></svg>"),
        "stray `<` inside tag attributes must be rejected"
    );
    assert!(
        is_safe_svg(r#"<svg>  <path d="M0 0"/>  </svg>"#),
        "inter-tag whitespace inside <svg> must pass"
    );
    assert!(
        is_safe_svg(r#"<svg><title id="a>b" lang='c>d'>ok</title></svg>"#),
        "quoted `>` inside double- and single-quoted attributes must pass"
    );
    assert!(
        is_safe_svg(r#"<svg width = "100" height = '50' data-x = "safe onclick=1" />"#),
        "spaced `=`, single/double quotes, and safe text containing `onclick=` must pass"
    );
    assert!(
        is_safe_svg(r#"<svg width=100 data-a="1=" data-b="&#65;" />"#),
        "unquoted attributes, trailing `=` in quotes, and benign entities must pass"
    );
    assert!(
        !is_safe_svg(r#"<svg data-a="1"onload="alert(1)"/>"#),
        "attribute handler immediately after closing quote must be rejected"
    );
    assert!(
        !is_safe_svg(r#"<svg href="https://example.com"/>"#),
        "blocked attribute name with benign value must be rejected"
    );
    for unsafe_val in [
        r#"<svg data-url="javascript:alert(1)"/>"#,
        "<svg data-url=javascript:alert(1)/>",
        "<svg data-url=\"java\0script:alert(1)\"/>",
        r#"<svg data-url="java script:alert(1)"/>"#,
        r#"<svg data-url="&#106;avascript:alert(1)"/>"#,
        r#"<svg data-url="&#x6a;avascript:alert(1)"/>"#,
        r#"<svg data-url="data:text/html,hi"/>"#,
        r#"<svg data-url="javascript&colon;alert(1)"></svg>"#,
        r#"<svg data-url="&#106&#97vascript:alert(1)"></svg>"#,
    ] {
        assert!(
            !is_safe_svg(unsafe_val),
            "unsafe attribute value on allowed tag/attribute must be rejected: {unsafe_val}"
        );
    }

    for bypass in [
        r"<?xml ><img src=x onerror=alert(1)> ?><svg></svg>",
        r#"<svg id="x"/onload="alert(1)"></svg>"#,
        r#"<svg id="x" /onload="alert(1)"></svg>"#,
        r#"<svg id="x"/href="https://evil.example/x.svg"></svg>"#,
        r#"<svg xlink:href="https://evil.example/x.svg"></svg>"#,
        r#"<svg xml:onload="alert(1)"></svg>"#,
    ] {
        assert!(
            !is_safe_svg(bypass),
            "HTML5 SVG/attribute bypass payload must be rejected: {bypass}"
        );
    }
}

#[test]
fn rdkit_svg_with_end_of_header_comment_is_accepted_and_malformed_comments_rejected() {
    let rdkit_svg = concat!(
        "<?xml version='1.0' encoding='iso-8859-1'?>\n",
        "<svg version='1.1' baseProfile='full'\n",
        "              xmlns='http://www.w3.org/2000/svg'\n",
        "                      xmlns:rdkit='http://www.rdkit.org/xml'\n",
        "                      xmlns:xlink='http://www.w3.org/1999/xlink'\n",
        "                  xml:space='preserve'\n",
        "width='250px' height='200px' viewBox='0 0 250 200'>\n",
        "<!-- END OF HEADER -->\n",
        "<rect style='opacity:1.0;fill:#FFFFFF;stroke:none' width='250' height='200' x='0' y='0'> </rect>\n",
        "<ellipse cx='125' cy='100' rx='10' ry='10' style='fill:#179E2E;stroke:#179E2E' />\n",
        "<path class='bond-0 atom-0 atom-1' d='M 40,100 L 125,100' style='fill:none;stroke:#000000;stroke-width:2px' />\n",
        "</svg>"
    );
    assert!(
        is_safe_svg(rdkit_svg),
        "RDKit SVG with XML declaration and END OF HEADER comment must pass"
    );
    assert!(
        sanitize_svg(Some(rdkit_svg.to_string()))
            .is_some_and(|cleaned| cleaned.starts_with("<svg")),
        "sanitize_svg must keep valid RDKit SVG and strip its XML prolog"
    );
    assert!(
        is_safe_svg(r#"<svg><!-- ok --><path d="M0 0"/></svg>"#),
        "valid element immediately after XML comment must pass"
    );
    assert!(
        !is_safe_svg("<svg><!-- ok --><script/></svg>"),
        "disallowed element immediately after XML comment must be rejected"
    );

    for bad_comment in [
        "<svg><!-- unclosed</svg>",
        "<svg><!-- a < b --></svg>",
        "<svg><!-- a > b --></svg>",
        "<svg><!--><script/></svg>",
        "<svg><!---><script/>--></svg>",
        "<svg><!-- a -- b --></svg>",
        "<svg><!-- a ---></svg>",
        "<!-- before --><svg></svg>",
        "<svg></svg><!-- after -->",
    ] {
        assert!(
            !is_safe_svg(bad_comment),
            "unsafe or misplaced XML comment must be rejected: {bad_comment}"
        );
    }
}
