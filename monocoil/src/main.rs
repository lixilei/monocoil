use monocoil_bus::PreassembledEvent;
use monocoil_kernel::{ComputePool, KernelConfig, KernelState, LoopAction};
use monocoil_queue::{KernelEvent, Priority, TaskSpec};
use monocoil_common::{TaskId, AgentId, ComputeRequirement};
use monocoil_runtime::loader;
use std::path::PathBuf;
use std::io::{self, Write};
use tokio::sync::mpsc;
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "monocoil=info,monocoil_kernel=info,warn".parse().unwrap())
        )
        .init();

    info!("monocoil kernel starting");

    let config = load_config()?;
    let providers_dir = PathBuf::from("providers");
    let agents_dir = PathBuf::from("agents");

    let pool = ComputePool::from_filesystem(&providers_dir)?;
    info!(providers = pool.units().len(), "compute pool initialized");

    for unit in pool.units() {
        info!(
            name = %unit.name, modality = ?unit.modality,
            tier = ?unit.tier, concurrency = unit.concurrency,
            "registered provider"
        );
    }

    let agent_count = loader::load_all_agents(&agents_dir).map(|a| a.len()).unwrap_or(0);
    info!(agents = agent_count, "agents loaded");

    let config_path = PathBuf::from("config/kernel.toml");
    let mut state = KernelState::new(
        config, pool, agents_dir.clone(),
        providers_dir.clone(), config_path,
    );
    let tx = state.sender();

    // Channel: kernel → REPL (task results)
    let (result_tx, mut result_rx) = mpsc::unbounded_channel::<String>();
    let shared_metrics = state.shared.clone();

    // Channel: stdin thread → async REPL (user input lines)
    let (line_tx, mut line_rx) = mpsc::unbounded_channel::<String>();

    // Spawn kernel loop
    tokio::spawn(async move {
        loop {
            match state.tick().await {
                LoopAction::TaskCompleted { task_id, output } => {
                    let msg = format!(
                        "\n[Task {}] Completed:\n{}\n",
                        &task_id.0.to_string()[..8], output.content
                    );
                    result_tx.send(msg).ok();
                }
                LoopAction::TaskFailed { task_id, error } => {
                    let msg = format!(
                        "\n[Task {}] Failed: {}\n",
                        &task_id.0.to_string()[..8], error
                    );
                    result_tx.send(msg).ok();
                }
                LoopAction::Shutdown => break,
                _ => {}
            }
        }
    });

    // Spawn blocking stdin reader — sends lines to async channel
    tokio::task::spawn_blocking(move || {
        let stdin = io::stdin();
        let mut buf = String::new();
        loop {
            buf.clear();
            match io::BufRead::read_line(&mut stdin.lock(), &mut buf) {
                Ok(0) => break,   // EOF
                Ok(_) => { line_tx.send(buf.trim().to_string()).ok(); }
                Err(_) => break,
            }
        }
    });

    // Banner
    println!("╔═══════════════════════════════════════╗");
    println!("║       Monocoil Agent Kernel v0.1      ║");
    println!("╠═══════════════════════════════════════╣");
    println!("║ Commands:                             ║");
    println!("║   run <agent> <input>  Submit task    ║");
    println!("║   agents               List agents    ║");
    println!("║   providers            List providers  ║");
    println!("║   status               Kernel metrics  ║");
    println!("║   memory               Memory store   ║");
    println!("║   edge                 Edge models    ║");
    println!("║   safety               Safety monitor  ║");
    println!("║   reload               Hot-reload all  ║");
    println!("║   quit                 Shutdown        ║");
    println!("╚═══════════════════════════════════════╝");
    println!();
    print!("monocoil> ");
    io::stdout().flush()?;

    // Async REPL: select between user input AND kernel results simultaneously
    loop {
        tokio::select! {
            // Kernel result arrived — print immediately, even if user hasn't typed
            Some(msg) = result_rx.recv() => {
                print!("{}", msg);
                print!("monocoil> ");
                io::stdout().flush().ok();
            }

            // User typed a line
            line_opt = line_rx.recv() => {
                let line = match line_opt {
                    Some(l) => l,
                    None => break, // stdin closed
                };

                if line.is_empty() {
                    print!("monocoil> ");
                    io::stdout().flush().ok();
                    continue;
                }

                let parts: Vec<&str> = line.splitn(3, ' ').collect();
                match parts[0] {
                    "quit" | "exit" | "q" => {
                        println!("Shutting down...");
                        break;
                    }
                    "agents" => {
                        let current_agents = loader::load_all_agents(&agents_dir).unwrap_or_default();
                        println!("Available agents:");
                        for agent in &current_agents {
                            println!("  {} — {}", agent.id.0, agent.description);
                        }
                        if current_agents.is_empty() {
                            println!("  (none found in agents/)");
                        }
                    }
                    "providers" => {
                        match ComputePool::from_filesystem(&providers_dir) {
                            Ok(pool) => {
                                println!("Available providers:");
                                for unit in pool.units() {
                                    println!(
                                        "  {} — {:?} / {:?} (concurrency: {})",
                                        unit.name, unit.modality, unit.tier, unit.concurrency
                                    );
                                }
                                if pool.units().is_empty() {
                                    println!("  (none found in providers/)");
                                }
                            }
                            Err(e) => println!("Error reading providers: {}", e),
                        }
                    }
                    "reload" => {
                        println!("Sending reload signal to kernel...");
                        tx.send(PreassembledEvent::warm(
                            KernelEvent::Reload,
                            Priority::new(200, 0),
                        )).ok();
                    }
                    "status" => {
                        let snap = shared_metrics.metrics.snapshot();
                        println!("Kernel Status:");
                        println!("  Tasks submitted:  {}", snap.tasks_submitted);
                        println!("  Tasks completed:  {}", snap.tasks_completed);
                        println!("  Tasks failed:     {}", snap.tasks_failed);
                        println!("  Preemptions:      {}", snap.preemptions);
                        println!("  Idle cycles:      {}", snap.idle_cycles);
                        println!("  Total tokens:     {}", snap.total_tokens);
                        println!(
                            "  Total cost:       ${:.4}",
                            snap.total_cost_microdollars as f64 / 1_000_000.0
                        );
                    }
                    "run" => {
                        if parts.len() < 3 {
                            println!("Usage: run <agent-name> <input>");
                        } else {
                            let agent_name = parts[1];
                            let input = parts[2];
                            let task_id = TaskId::new();
                            println!(
                                "Submitting task {} to agent '{}'...",
                                &task_id.0.to_string()[..8], agent_name
                            );
                            tx.send(PreassembledEvent::warm(
                                KernelEvent::UserTask(TaskSpec {
                                    id: task_id,
                                    agent_id: AgentId(agent_name.to_string()),
                                    input: input.to_string(),
                                    compute: ComputeRequirement::default(),
                                    urgency_override: None,
                                }),
                                Priority::new(128, 0),
                            )).ok();
                        }
                    }
                    "memory" => {
                        let store = shared_metrics.memory_store.lock().await;
                        println!("Memory Store:");
                        println!("  Total entries: {}", store.count());
                    }
                    "edge" => {
                        let models = shared_metrics.edge_models.lock().await;
                        println!("Edge Models:");
                        if models.is_empty() {
                            println!("  (no local models configured)");
                        } else {
                            for mgr in models.iter() {
                                println!("  {} — {:?}", mgr.config().model_path, mgr.status());
                            }
                        }
                    }
                    "safety" => {
                        let monitor = shared_metrics.safety_monitor.lock().await;
                        let level = monitor.current_level();
                        let wcrt = monitor.wcrt.worst_case();
                        let budget = monitor.wcrt.budget();
                        let safe = monitor.is_safe();
                        println!("Safety Monitor:");
                        println!("  Degradation level: {:?}", level);
                        println!("  WCRT budget:       {}ms", budget.as_millis());
                        println!("  WCRT worst case:   {}ms", wcrt.as_millis());
                        println!("  Within budget:     {}", if safe { "yes" } else { "NO - DEGRADED" });
                        if let Some(p99) = monitor.wcrt.p99() {
                            println!("  P99 latency:       {}ms", p99.as_millis());
                        }
                    }
                    _ => {
                        println!("Unknown command: '{}'. Try: run, agents, providers, status, memory, edge, safety, reload, quit", parts[0]);
                    }
                }
                print!("monocoil> ");
                io::stdout().flush().ok();
            }

            // Ctrl+C
            _ = tokio::signal::ctrl_c() => {
                println!("\nShutting down...");
                break;
            }
        }
    }

    // Force exit — the spawn_blocking stdin thread can't be cancelled
    // and will block tokio shutdown indefinitely.
    std::process::exit(0);
}

fn load_config() -> anyhow::Result<KernelConfig> {
    let config_path = PathBuf::from("config/kernel.toml");
    if config_path.exists() {
        let content = std::fs::read_to_string(&config_path)?;
        let config: KernelConfig = toml::from_str(&content)?;
        info!("loaded config from {}", config_path.display());
        Ok(config)
    } else {
        info!("no config/kernel.toml found, using defaults");
        Ok(KernelConfig::default())
    }
}
