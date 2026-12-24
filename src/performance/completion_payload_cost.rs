//! Isolates the unchanged-frame payload handoff, not egui layout or GPU costs.
use crate::{lsp::protocol, test_allocations::allocated};
use std::{hint::black_box, time::Instant};

fn fixture() -> Vec<protocol::CompletionItem> {
    (0..256)
        .map(|index| protocol::CompletionItem {
            origin: protocol::CompletionOrigin::LanguageServer,
            label: format!("completion_{index}"),
            detail: None,
            documentation: Some("documentation ".repeat(300)),
            insert_text: "alpha".into(),
            insert_text_is_snippet: false,
            text_edit: None,
            additional_text_edits: Vec::new(),
            sort_text: None,
            filter_text: None,
        })
        .collect()
}

#[test]
#[ignore = "optimized local payload-allocation probe, not a UI timing assertion"]
fn completion_payload_cost_probe() {
    let items = fixture();
    println!("case,sample,iterations,total_ns,allocated_bytes");
    for borrowed in [false, true] {
        let operation = || {
            if borrowed {
                black_box(items.as_slice());
            } else {
                black_box(items.clone());
            }
        };
        for _ in 0..5 {
            operation();
        }
        for sample in 0..7 {
            let start = Instant::now();
            let (_, bytes) = allocated(|| {
                for _ in 0..1000 {
                    operation();
                }
            });
            println!(
                "{},{sample},1000,{},{}",
                if borrowed { "borrowed" } else { "cloned" },
                start.elapsed().as_nanos(),
                bytes
            );
        }
    }
}
