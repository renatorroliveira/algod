//! Measures a whole class submitting at once, and what it does to its neighbors.

use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use bytes::Bytes;
use sandbox_protocol::Ending;
use serde::Serialize;
use tokio::task::JoinSet;

use crate::container::Timing;
use crate::sandbox::{Compiled, Sandbox};
use crate::settings::Limits;

/// What a typical student writes: everything included, a loop, some output.
const TYPICAL: &str = r#"#include <bits/stdc++.h>
using namespace std;
int main() {
    int n;
    cin >> n;
    vector<long long> v(n);
    for (int i = 0; i < n; i++) v[i] = (i * 7919LL) % 10007;
    sort(v.begin(), v.end());
    map<long long, int> times;
    for (auto x : v) times[x]++;
    long long total = 0;
    for (auto& [value, count] : times) total += value * count;
    cout << total << endl;
}
"#;

/// A fixed amount of work: about a second on a current machine.
const WORK: &str = r#"#include <cstdio>
int main() {
    unsigned long x = 1;
    for (long i = 0; i < 700000000; i++) x = x * 6364136223846793005UL + 1442695040888963407UL;
    printf("%lu\n", x);
}
"#;

const ENDLESS: &str = "int main() { for (;;) {} }";

#[derive(Debug, Serialize)]
pub struct Spread {
    pub least: f64,
    pub median: f64,
    pub p95: f64,
    pub most: f64,
}

impl Spread {
    fn of(mut values: Vec<f64>) -> Self {
        values.sort_by(f64::total_cmp);
        let at = |share: f64| {
            let last = values.len().saturating_sub(1);
            values
                .get((last as f64 * share).round() as usize)
                .copied()
                .unwrap_or(f64::NAN)
        };
        Self {
            least: at(0.0),
            median: at(0.5),
            p95: at(0.95),
            most: at(1.0),
        }
    }
}

impl std::fmt::Display for Spread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "least {:>7.0}  median {:>7.0}  p95 {:>7.0}  most {:>7.0}",
            self.least, self.median, self.p95, self.most
        )
    }
}

#[derive(Debug, Serialize)]
pub struct Class {
    pub submissions: usize,
    pub cases: usize,
    pub slots: usize,
    pub share_container: bool,
    pub total_s: f64,
    /// From the moment everyone submits to the last result of each submission.
    pub wait_ms: Spread,
    pub compile_cpu_ms: Spread,
    pub case_cpu_ms: Spread,
    pub create_ms: Spread,
    pub start_ms: Spread,
}

pub async fn class(sandbox: &Sandbox, submissions: usize, cases: usize) -> Result<Class> {
    let started = Instant::now();
    // Stops the rest when one fails or the measurement is interrupted.
    let mut tasks = JoinSet::new();
    for number in 0..submissions {
        let sandbox = sandbox.clone();
        tasks.spawn(async move {
            // Different for each student, so nothing can be reused by accident.
            let source = format!("// student {number}\n{TYPICAL}");
            let compiled = sandbox.compile(source.into()).await?;
            let Compiled::Program(program) = compiled.outcome else {
                bail!("a normal program didn't compile: {:?}", compiled.outcome);
            };
            let inputs: Vec<Bytes> = (0..cases)
                .map(|case| Bytes::from(format!("{}\n", 1000 * (case + 1))))
                .collect();
            let results = sandbox.run(&program, &inputs).await?;
            for result in &results {
                if result.run.report.ending != Ending::Exited(0) || result.run.stdout.is_empty() {
                    bail!("a normal program failed: {:?}", result.run);
                }
            }
            let waited = started.elapsed().as_secs_f64() * 1000.0;
            let compile_cpu = compiled.report.map_or(0.0, |r| r.cpu_us as f64 / 1000.0);
            Ok((waited, compile_cpu, compiled.timing, results))
        });
    }
    let mut waits = Vec::new();
    let mut compile_cpu = Vec::new();
    let mut case_cpu = Vec::new();
    let mut timings: Vec<Timing> = Vec::new();
    while let Some(task) = tasks.join_next().await {
        let (waited, compile, timing, results) = task??;
        waits.push(waited);
        compile_cpu.push(compile);
        timings.push(timing);
        for result in results {
            case_cpu.push(result.run.report.cpu_us as f64 / 1000.0);
            timings.extend(result.timing);
        }
    }
    let total_s = started.elapsed().as_secs_f64();
    Ok(Class {
        submissions,
        cases,
        slots: sandbox.settings.slots,
        share_container: sandbox.settings.share_container,
        total_s,
        wait_ms: Spread::of(waits),
        compile_cpu_ms: Spread::of(compile_cpu),
        case_cpu_ms: Spread::of(case_cpu),
        create_ms: Spread::of(timings.iter().map(|t| t.create_ms).collect()),
        start_ms: Spread::of(timings.iter().map(|t| t.start_ms).collect()),
    })
}

#[derive(Debug, Serialize)]
pub struct Neighbor {
    pub attackers: usize,
    /// Real time of a fixed piece of work in a container with normal priority.
    pub alone_ms: Spread,
    pub beside_attack_ms: Spread,
}

/// Compares the speed of a normal container alone and beside endless programs in
/// every other slot. The normal container plays the website.
pub async fn neighbor(sandbox: &Sandbox, rounds: usize) -> Result<Neighbor> {
    const NORMAL_PRIORITY: i64 = 1024;
    let website = sandbox.with_run_limits(Limits {
        cpu: Duration::from_secs(30),
        wall: Duration::from_secs(60),
        ..sandbox.settings.run.clone()
    });
    let attackers = sandbox.settings.slots - 1;
    let work = build(sandbox, WORK).await?;
    let endless = build(sandbox, ENDLESS).await?;
    let measure = async || -> Result<Vec<f64>> {
        let mut times = Vec::new();
        for _ in 0..rounds {
            let talk = website
                .run_container(&work, &[Bytes::new()], NORMAL_PRIORITY)
                .await?;
            let Some(run) = talk.runs.first() else {
                bail!("the work didn't finish: {:?}", talk.end);
            };
            if run.report.ending != Ending::Exited(0) {
                bail!("the work didn't finish: {:?}", run.report.ending);
            }
            times.push(run.report.wall_us as f64 / 1000.0);
        }
        Ok(times)
    };
    let alone = measure().await?;
    let mut attack = JoinSet::new();
    for _ in 0..attackers {
        let (sandbox, endless) = (sandbox.clone(), endless.clone());
        attack.spawn(async move {
            loop {
                let _ = sandbox.run(&endless, &[Bytes::new()]).await;
            }
        });
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    let beside = measure().await?;
    Ok(Neighbor {
        attackers,
        alone_ms: Spread::of(alone),
        beside_attack_ms: Spread::of(beside),
    })
}

async fn build(sandbox: &Sandbox, source: &'static str) -> Result<Bytes> {
    match sandbox.compile(source.into()).await?.outcome {
        Compiled::Program(program) => Ok(program),
        other => bail!("doesn't compile: {other:?}"),
    }
}
