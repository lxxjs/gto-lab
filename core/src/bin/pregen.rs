//! Generate preflop range data for the web app.
//! Usage: cargo run --release --bin pregen -- <out.json> [samples_per_pair]

use gto_core::cards::class_combo_count;
use gto_core::preflop::*;

fn arr(v: &[f32]) -> String {
    let parts: Vec<String> = v.iter().map(|x| format!("{}", (x * 100.0).round() as i32)).collect();
    format!("[{}]", parts.join(","))
}

fn spot(kind: &str, hero: usize, villain: Option<usize>, actions: &[(&str, Vec<f32>)]) -> String {
    let names: Vec<String> = actions.iter().map(|(n, _)| format!("\"{n}\"")).collect();
    let freqs: Vec<String> = actions.iter().map(|(_, v)| arr(v)).collect();
    format!(
        r#"{{"kind":"{kind}","hero":"{}","villain":{},"actions":[{}],"freqs":[{}]}}"#,
        POSITIONS[hero],
        villain.map(|v| format!("\"{}\"", POSITIONS[v])).unwrap_or("null".into()),
        names.join(","),
        freqs.join(",")
    )
}

fn pct(v: &[f32]) -> f32 {
    (0..169).map(|c| v[c] * class_combo_count(c) as f32).sum::<f32>() / 1326.0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or("preflop.json".into());
    let samples: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(4000);

    eprintln!("equity matrix ({samples} samples per pair)...");
    let t0 = std::time::Instant::now();
    let tables = Tables { eq: equity_matrix(samples), compat: compat_counts() };
    eprintln!("  done in {:.1}s", t0.elapsed().as_secs_f32());

    let mut stack_json = Vec::new();

    for &stack in &[8.0f32, 10.0, 12.0, 15.0] {
        let mut spots = Vec::new();
        for opener in 0..7 {
            let pf = push_fold(&tables, opener, stack, 3000);
            eprintln!("  {stack}bb {} jam {:.1}%", POSITIONS[opener], pct(&pf.jam) * 100.0);
            spots.push(spot("rfi", opener, None, &[("jam", pf.jam.clone())]));
            for j in opener + 1..8 {
                spots.push(spot("vs_jam", j, Some(opener), &[("call", pf.call[j].clone())]));
            }
        }
        stack_json.push(format!(r#"{{"bb":{stack},"method":"nash","spots":[{}]}}"#, spots.join(",")));
    }

    for &stack in &[20.0f32, 25.0, 30.0, 40.0, 60.0, 100.0] {
        let score = playability_score(&tables, stack);
        let order = ranked(&score);
        let er = tables.eq_vs_random();
        let raw_order = ranked(&er);
        let none = vec![0f32; 169];
        let soft = 0.012;
        let mut spots = Vec::new();
        for opener in 0..7 {
            let open = band(&order, 0.0, open_pct(opener, stack), soft, &none);
            spots.push(spot("rfi", opener, None, &[("raise", open)]));
            for hero in opener + 1..8 {
                let (three, call) = response_pct(opener, hero, stack);
                let shallow = stack <= 30.0;
                if shallow {
                    // jam-or-flat: linear jam range by raw equity, flats from playable hands
                    let jam = band(&raw_order, 0.0, three, soft * 0.5, &none);
                    let flat = band(&order, 0.0, call, soft, &jam);
                    spots.push(spot("vs_open", hero, Some(opener), &[("jam", jam), ("call", flat)]));
                } else {
                    let value = band(&raw_order, 0.0, three * 0.6, soft * 0.5, &none);
                    let flat = band(&order, 0.0, call, soft, &value);
                    let used: Vec<f32> = (0..169).map(|c| (value[c] + flat[c]).min(1.0)).collect();
                    // bluffs: best remaining playable hands, preferring suited
                    let bluff_score: Vec<f32> = (0..169)
                        .map(|c| {
                            let (r, k) = (c / 13, c % 13);
                            score[c] + if r < k { 0.05 } else { -0.05 }
                        })
                        .collect();
                    let bluff = band(&ranked(&bluff_score), 0.0, three * 0.4, soft * 0.5, &used);
                    let threebet: Vec<f32> = (0..169).map(|c| (value[c] + bluff[c]).min(1.0)).collect();
                    spots.push(spot("vs_open", hero, Some(opener), &[("3bet", threebet), ("call", flat)]));
                }
            }
        }
        stack_json.push(format!(r#"{{"bb":{stack},"method":"heuristic","spots":[{}]}}"#, spots.join(",")));
    }

    let json = format!(
        r#"{{"format":"8-max MTT, SB 0.5bb, BB 1bb, BB ante 1bb","positions":[{}],"stacks":[{}]}}"#,
        POSITIONS.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(","),
        stack_json.join(",")
    );
    std::fs::write(&out, json).expect("write output");
    eprintln!("wrote {out}");
}
