use crate::control::{CpuMemoryRouting, WorkerTypeQuery};
use crate::internal::scheduler::query::compute_new_worker_query;
use crate::internal::server::core::Core;
use crate::internal::server::reactor::on_cancel_tasks;
use crate::internal::tests::utils::env::TestEnv;
use crate::internal::tests::utils::task::TaskBuilder;
use crate::resources::{ResourceDescriptor, ResourceDescriptorItem, ResourceDescriptorKind};
use crate::tests::utils::env::TestComm;
use crate::tests::utils::worker::WorkerBuilder;
use std::time::Duration;

#[test]
fn allocation_time_tier_reuses_existing_workers_without_extra_tier() {
    for (task_hours, remaining_seconds) in [(1, 3601), (24, 86401), (48, 172801), (72, 259201)] {
        let mut rt = TestEnv::new();
        rt.new_worker(&WorkerBuilder::new(2).time_limit_s(remaining_seconds));
        let task = rt.new_task(&TaskBuilder::new().cpus(2).time_request(task_hours * 3600));
        // ServerRef::new_worker_query schedules existing workers before planning allocations.
        rt.schedule();
        assert!(rt.core().get_task(task).is_assigned());
        let queries = [0, 3, 12, 24, 72, 168]
            .windows(2)
            .map(|hours| WorkerTypeQuery {
                cpu_memory_routing: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(2),
                time_limit: Some(Duration::from_secs(hours[1] * 3600)),
                allocation_task_time_range: Some(
                    Duration::from_secs(hours[0] * 3600)..Duration::from_secs(hours[1] * 3600),
                ),
                max_sn_workers: 1,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            })
            .collect::<Vec<_>>();
        let response = compute_new_worker_query(rt.core(), &queries);
        assert_eq!(response.single_node_workers_per_query, vec![0; 5]);
        assert!(rt.core().get_task(task).is_assigned());
    }
}

#[test]
fn allocation_time_tier_uses_next_tier_when_existing_worker_has_insufficient_time() {
    let mut rt = TestEnv::new();
    rt.new_worker(&WorkerBuilder::new(2).time_limit_s(23 * 3600));
    rt.new_task(&TaskBuilder::new().cpus(2).time_request(24 * 3600));
    let queries = [0, 3, 12, 24, 72, 168]
        .windows(2)
        .map(|hours| WorkerTypeQuery {
            cpu_memory_routing: None,
            partial: false,
            descriptor: ResourceDescriptor::simple_cpus(2),
            time_limit: Some(Duration::from_secs(hours[1] * 3600)),
            allocation_task_time_range: Some(
                Duration::from_secs(hours[0] * 3600)..Duration::from_secs(hours[1] * 3600),
            ),
            max_sn_workers: 1,
            max_workers_per_allocation: 1,
            min_utilization: 0.0,
        })
        .collect::<Vec<_>>();
    let response = compute_new_worker_query(rt.core(), &queries);
    assert_eq!(response.single_node_workers_per_query, vec![0, 0, 0, 1, 0]);
}

#[test]
fn test_query_no_tasks() {
    let mut core = Core::default();
    let r = compute_new_worker_query(
        &mut core,
        &[WorkerTypeQuery {
            cpu_memory_routing: None,
            allocation_task_time_range: None,
            partial: false,
            descriptor: ResourceDescriptor::simple_cpus(4),
            time_limit: None,
            max_sn_workers: 2,
            max_workers_per_allocation: 1,
            min_utilization: 0.0,
        }],
    );
    assert_eq!(r.single_node_workers_per_query, vec![0]);
    assert!(r.multi_node_allocations.is_empty());
}

#[test]
fn test_query_enough_workers() {
    let mut rt = TestEnv::new();
    rt.new_workers_cpus(&[2, 3]);
    rt.new_tasks_cpus(&[3, 1, 1]);

    rt.schedule();

    let r = compute_new_worker_query(
        rt.core(),
        &[WorkerTypeQuery {
            cpu_memory_routing: None,
            allocation_task_time_range: None,
            partial: false,
            descriptor: ResourceDescriptor::simple_cpus(4),
            time_limit: None,
            max_sn_workers: 2,
            max_workers_per_allocation: 1,
            min_utilization: 0.0,
        }],
    );
    assert_eq!(r.single_node_workers_per_query, vec![0]);
    assert!(r.multi_node_allocations.is_empty());
}

#[test]
fn test_query_no_enough_workers1() {
    let mut rt = TestEnv::new();
    rt.new_workers_cpus(&[2, 3]);
    rt.new_tasks_cpus(&[3, 3, 1]);
    rt.schedule();

    let r = compute_new_worker_query(
        rt.core(),
        &[
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(2),
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(3),
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            },
        ],
    );
    assert_eq!(r.single_node_workers_per_query, vec![0, 1]);
    assert!(r.multi_node_allocations.is_empty());
}

#[test]
fn test_query_enough_workers2() {
    let mut rt = TestEnv::new();

    let w1 = rt.new_worker_cpus(2);

    rt.new_task_running(&TaskBuilder::new(), w1);
    rt.new_task_assigned(&TaskBuilder::new(), w1);
    rt.schedule();

    let r = compute_new_worker_query(
        rt.core(),
        &[
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(2),
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(3),
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            },
        ],
    );
    assert_eq!(r.single_node_workers_per_query, vec![0, 0]);
    assert!(r.multi_node_allocations.is_empty());
}

#[test]
fn test_query_not_enough_workers3() {
    let mut rt = TestEnv::new();

    let w1 = rt.new_worker_cpus(2);

    let t = TaskBuilder::new();
    rt.new_task_running(&t, w1);
    rt.new_task_assigned(&t, w1);
    rt.new_task(&t);
    rt.schedule();

    let r = compute_new_worker_query(
        rt.core(),
        &[
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(2),
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(3),
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            },
        ],
    );
    assert_eq!(r.single_node_workers_per_query, vec![1, 0]);
    assert!(r.multi_node_allocations.is_empty());
}

#[test]
fn test_query_many_workers_needed() {
    let mut rt = TestEnv::new();

    rt.new_workers_cpus(&[4, 4, 4]);
    rt.new_tasks(100, &TaskBuilder::new());

    rt.schedule();

    let r = compute_new_worker_query(
        rt.core(),
        &[
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(2),
                time_limit: None,
                max_sn_workers: 5,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(1),
                time_limit: None,
                max_sn_workers: 1,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(3),
                time_limit: None,
                max_sn_workers: 200,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            },
        ],
    );
    assert_eq!(r.single_node_workers_per_query, vec![5, 1, 26]);
    assert!(r.multi_node_allocations.is_empty());
}

#[test]
fn test_query_multi_node_tasks() {
    let mut rt = TestEnv::new();

    rt.new_workers_cpus(&[4, 4, 4]);

    rt.new_tasks(5, &TaskBuilder::new().n_nodes(3));
    rt.new_tasks(10, &TaskBuilder::new().n_nodes(6));
    rt.new_tasks(5, &TaskBuilder::new().n_nodes(12));
    rt.new_tasks(20, &TaskBuilder::new().n_nodes(3).user_priority(10));
    rt.new_task(&TaskBuilder::new().n_nodes(1));

    rt.schedule();

    let r = compute_new_worker_query(
        rt.core(),
        &[
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(1),
                time_limit: None,
                max_sn_workers: 1,
                max_workers_per_allocation: 3,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(1),
                time_limit: None,
                max_sn_workers: 1,
                max_workers_per_allocation: 11,
                min_utilization: 0.0,
            },
        ],
    );
    assert_eq!(r.single_node_workers_per_query, vec![0, 0]);
    assert_eq!(r.multi_node_allocations.len(), 3);
    assert_eq!(r.multi_node_allocations[0].worker_type, 0);
    assert_eq!(r.multi_node_allocations[0].worker_per_allocation, 1);
    assert_eq!(r.multi_node_allocations[0].max_allocations, 1);

    assert_eq!(r.multi_node_allocations[1].worker_type, 0);
    assert_eq!(r.multi_node_allocations[1].worker_per_allocation, 3);
    assert_eq!(r.multi_node_allocations[1].max_allocations, 24); // <-- Total is 25, but one is running

    assert_eq!(r.multi_node_allocations[2].worker_type, 1);
    assert_eq!(r.multi_node_allocations[2].worker_per_allocation, 6);
    assert_eq!(r.multi_node_allocations[2].max_allocations, 10);
}

#[test]
fn test_query_multi_node_time_limit() {
    let mut rt = TestEnv::new();

    rt.new_task(&TaskBuilder::new().n_nodes(4).time_request(750));
    rt.schedule();

    for (secs, allocs) in [(740, 0), (760, 1)] {
        let r = compute_new_worker_query(
            rt.core(),
            &[WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(1),
                time_limit: Some(Duration::from_secs(secs)),
                max_sn_workers: 4,
                max_workers_per_allocation: 4,
                min_utilization: 0.0,
            }],
        );
        assert_eq!(r.multi_node_allocations.len(), allocs);
    }
}

#[test]
fn test_query_min_utilization1() {
    let mut rt = TestEnv::new();
    rt.new_tasks_cpus(&[3, 1, 1]);

    rt.schedule();

    for (min_utilization, alloc_value, cpus) in &[
        (0.5, 0, 12),
        (0.3, 1, 12),
        (0.8, 0, 12),
        (1.0, 1, 5),
        (0.5, 2, 3),
        (0.7, 1, 3),
    ] {
        let r = compute_new_worker_query(
            rt.core(),
            &[WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: ResourceDescriptor::simple_cpus(*cpus),
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: *min_utilization,
            }],
        );
        assert_eq!(r.single_node_workers_per_query, vec![*alloc_value]);
        assert!(r.multi_node_allocations.is_empty());
    }
}

#[test]
fn test_query_min_utilization2() {
    let mut rt = TestEnv::new();
    rt.new_named_resource("gpus");
    rt.new_tasks(2, &TaskBuilder::new().cpus(10).add_resource(1, 20));

    rt.schedule();

    for (min_utilization, alloc_value, cpus, gpus) in &[
        (0.49, 1, 29, 40),
        (0.49, 0, 29, 30),
        (0.67, 0, 41, 30),
        (0.50, 0, 41, 200),
        (0.45, 1, 39, 200),
    ] {
        let descriptor = ResourceDescriptor::new(
            vec![
                ResourceDescriptorItem {
                    name: "cpus".into(),
                    kind: ResourceDescriptorKind::simple_indices(*cpus),
                },
                ResourceDescriptorItem {
                    name: "gpus".into(),
                    kind: ResourceDescriptorKind::simple_indices(*gpus),
                },
            ],
            Default::default(),
        );
        let r = compute_new_worker_query(
            rt.core(),
            &[WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor,
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: *min_utilization,
            }],
        );
        assert_eq!(r.single_node_workers_per_query, vec![*alloc_value]);
        assert!(r.multi_node_allocations.is_empty());
    }
}

#[test]
fn test_query_min_utilization3() {
    let mut rt = TestEnv::new();
    rt.new_tasks(2, &TaskBuilder::new().cpus(2));

    let descriptor = ResourceDescriptor::new(
        vec![ResourceDescriptorItem {
            name: "cpus".into(),
            kind: ResourceDescriptorKind::simple_indices(4),
        }],
        Default::default(),
    );
    let r = compute_new_worker_query(
        rt.core(),
        &[WorkerTypeQuery {
            cpu_memory_routing: None,
            allocation_task_time_range: None,
            partial: false,
            descriptor,
            time_limit: None,
            max_sn_workers: 2,
            max_workers_per_allocation: 1,
            min_utilization: 1.0,
        }],
    );
    assert_eq!(r.single_node_workers_per_query, vec![1]);
    assert!(r.multi_node_allocations.is_empty());
}

#[test]
fn test_query_min_utilization_vs_partial() {
    for (cpu_tasks, gpu_tasks, alloc) in [
        (1, 0, 0),
        (2, 0, 1),
        (3, 0, 1),
        (4, 1, 2),
        (1, 1, 1),
        (2, 1, 1),
        (3, 1, 2),
        (4, 1, 2),
        (0, 1, 0),
        (0, 2, 1),
        (0, 3, 1),
        (0, 4, 2),
        (0, 0, 0),
    ] {
        let mut rt = TestEnv::new();
        rt.new_named_resource("gpus");
        rt.new_tasks(cpu_tasks, &TaskBuilder::new().cpus(2));
        rt.new_tasks(gpu_tasks, &TaskBuilder::new().cpus(2).add_resource(1, 1));

        let descriptor = ResourceDescriptor::new(
            vec![ResourceDescriptorItem {
                name: "cpus".into(),
                kind: ResourceDescriptorKind::simple_indices(4),
            }],
            Default::default(),
        );
        let r = compute_new_worker_query(
            rt.core(),
            &[WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true, // !!! Worker is partial!
                descriptor,
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: 1.0,
            }],
        );
        assert_eq!(r.single_node_workers_per_query, vec![alloc]);
        assert!(r.multi_node_allocations.is_empty());
    }
}

#[test]
fn test_query_min_utilization_vs_partial2() {
    for (cpu_tasks, alloc) in [(1, 1), (2, 1), (3, 1), (4, 1), (0, 0)] {
        let mut rt = TestEnv::new();
        rt.new_tasks(cpu_tasks, &TaskBuilder::new().cpus(2));

        let descriptor = ResourceDescriptor::new(vec![], Default::default());
        let r = compute_new_worker_query(
            rt.core(),
            &[WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true, // !!! Worker is partial!
                descriptor,
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: 1.0,
            }],
        );
        assert_eq!(r.single_node_workers_per_query, vec![alloc]);
        assert!(r.multi_node_allocations.is_empty());
    }
}

#[test]
fn test_query_min_time2() {
    let mut rt = TestEnv::new();
    let t1 = TaskBuilder::new()
        .cpus(1)
        .time_request(100)
        .next_variant()
        .cpus(4)
        .time_request(50);
    rt.new_task(&t1);
    rt.schedule();

    for (cpus, secs, alloc) in [(2, 75, 0), (1, 101, 1), (4, 50, 1)] {
        let descriptor = ResourceDescriptor::new(
            vec![ResourceDescriptorItem {
                name: "cpus".into(),
                kind: ResourceDescriptorKind::simple_indices(cpus),
            }],
            Default::default(),
        );
        let r = compute_new_worker_query(
            rt.core(),
            &[WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: false,
                descriptor: descriptor.clone(),
                time_limit: Some(Duration::from_secs(secs)),
                max_sn_workers: 2,
                max_workers_per_allocation: 1,
                min_utilization: 0.0f32,
            }],
        );
        assert_eq!(r.single_node_workers_per_query, vec![alloc]);
        assert!(r.multi_node_allocations.is_empty());
    }
}

#[test]
fn test_query_min_time1() {
    let mut rt = TestEnv::new();
    rt.new_task(&TaskBuilder::new().cpus(1).time_request(100));
    rt.new_task(&TaskBuilder::new().cpus(10).time_request(100));

    rt.schedule();

    let descriptor = ResourceDescriptor::new(
        vec![ResourceDescriptorItem {
            name: "cpus".into(),
            kind: ResourceDescriptorKind::simple_indices(10),
        }],
        Default::default(),
    );
    let r = compute_new_worker_query(
        rt.core(),
        &[WorkerTypeQuery {
            cpu_memory_routing: None,
            allocation_task_time_range: None,
            partial: false,
            descriptor: descriptor.clone(),
            time_limit: Some(Duration::from_secs(99)),
            max_sn_workers: 2,
            max_workers_per_allocation: 1,
            min_utilization: 0.0f32,
        }],
    );
    assert_eq!(r.single_node_workers_per_query, vec![0]);
    assert!(r.multi_node_allocations.is_empty());

    let r = compute_new_worker_query(
        rt.core(),
        &[WorkerTypeQuery {
            cpu_memory_routing: None,
            allocation_task_time_range: None,
            partial: false,
            descriptor: descriptor.clone(),
            time_limit: Some(Duration::from_secs(101)),
            max_sn_workers: 2,
            max_workers_per_allocation: 1,
            min_utilization: 0.0f32,
        }],
    );
    assert_eq!(r.single_node_workers_per_query, vec![2]);
    assert!(r.multi_node_allocations.is_empty());

    let descriptor = ResourceDescriptor::new(
        vec![ResourceDescriptorItem {
            name: "cpus".into(),
            kind: ResourceDescriptorKind::simple_indices(1),
        }],
        Default::default(),
    );
    let r = compute_new_worker_query(
        rt.core(),
        &[WorkerTypeQuery {
            cpu_memory_routing: None,
            allocation_task_time_range: None,
            partial: false,
            descriptor,
            time_limit: Some(Duration::from_secs(101)),
            max_sn_workers: 2,
            max_workers_per_allocation: 1,
            min_utilization: 0.0f32,
        }],
    );
    assert_eq!(r.single_node_workers_per_query, vec![1]);
    assert!(r.multi_node_allocations.is_empty());
}

#[test]
fn test_query_sn_leftovers1() {
    for (n, m) in [(1, 0), (4, 0), (8, 0), (9, 1), (12, 1)] {
        let mut rt = TestEnv::new();

        rt.new_workers_cpus(&[4]);
        rt.new_tasks(n, &TaskBuilder::new().cpus(1).time_request(5_000));

        rt.schedule();

        let r = compute_new_worker_query(
            rt.core(),
            &[
                WorkerTypeQuery {
                    cpu_memory_routing: None,
                    allocation_task_time_range: None,
                    partial: false,
                    descriptor: ResourceDescriptor::simple_cpus(2),
                    time_limit: None,
                    max_sn_workers: 2,
                    max_workers_per_allocation: 1,
                    min_utilization: 0.0,
                },
                WorkerTypeQuery {
                    cpu_memory_routing: None,
                    allocation_task_time_range: None,
                    partial: true,
                    descriptor: ResourceDescriptor::new(Vec::new(), Default::default()),
                    time_limit: None,
                    max_sn_workers: 2,
                    max_workers_per_allocation: 1,
                    min_utilization: 0.0,
                },
            ],
        );
        assert_eq!(r.single_node_workers_per_query[1], m);
    }
}

#[test]
fn test_query_sn_leftovers2() {
    for (cpus, out) in [(1, 0), (2, 3)] {
        let mut rt = TestEnv::new();
        rt.new_tasks(100, &TaskBuilder::new().cpus(2));
        rt.schedule();

        let r = compute_new_worker_query(
            rt.core(),
            &[WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true,
                descriptor: ResourceDescriptor::simple_cpus(cpus),
                time_limit: None,
                max_sn_workers: 3,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            }],
        );
        assert_eq!(r.single_node_workers_per_query, vec![out]);
    }
}

#[test]
fn test_query_sn_leftovers() {
    let mut rt = TestEnv::new();

    rt.new_task(&TaskBuilder::new().cpus(4).time_request(750));
    rt.new_task(&TaskBuilder::new().cpus(8).time_request(1750));
    rt.schedule();

    let r = compute_new_worker_query(
        rt.core(),
        &[
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true,
                descriptor: ResourceDescriptor::new(Vec::new(), Default::default()),
                time_limit: Some(Duration::from_secs(1000)),
                max_sn_workers: 3,
                max_workers_per_allocation: 3,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true,
                descriptor: ResourceDescriptor::new(Vec::new(), Default::default()),
                time_limit: Some(Duration::from_secs(50)),
                max_sn_workers: 3,
                max_workers_per_allocation: 3,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true,
                descriptor: ResourceDescriptor::new(Vec::new(), Default::default()),
                time_limit: None,
                max_sn_workers: 3,
                max_workers_per_allocation: 3,
                min_utilization: 0.0,
            },
        ],
    );
    assert_eq!(r.single_node_workers_per_query, vec![1, 0, 1]);
}

#[test]
fn test_query_partial_query_cpus() {
    let mut rt = TestEnv::new();

    rt.new_task_cpus(4);
    rt.new_tasks(4, &TaskBuilder::new().cpus(8));
    rt.schedule();

    let r = compute_new_worker_query(
        rt.core(),
        &[
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true,
                descriptor: ResourceDescriptor::simple_cpus(4),
                time_limit: None,
                max_sn_workers: 2,
                max_workers_per_allocation: 3,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true,
                descriptor: ResourceDescriptor::simple_cpus(16),
                time_limit: Some(Duration::from_secs(50)),
                max_sn_workers: 5,
                max_workers_per_allocation: 3,
                min_utilization: 0.0,
            },
            WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true,
                descriptor: ResourceDescriptor::new(Vec::new(), Default::default()),
                time_limit: None,
                max_sn_workers: 3,
                max_workers_per_allocation: 3,
                min_utilization: 0.0,
            },
        ],
    );
    assert_eq!(r.single_node_workers_per_query, vec![1, 2, 0]);
}

#[test]
fn test_query_partial_query_gpus1() {
    for (gpus, has_extra, out) in [
        (Some(4), false, 3),
        (Some(4), true, 3),
        (None, false, 2),
        (None, true, 2),
        (Some(0), false, 0),
        (Some(0), true, 0),
        (Some(100), false, 2),
        (Some(100), true, 2),
    ] {
        let mut rt = TestEnv::new();
        rt.new_named_resource("gpus");
        rt.new_named_resource("foo");
        let mut builder = TaskBuilder::new().cpus(1).add_resource(1, 2);
        if has_extra {
            builder = builder.add_resource(2, 1);
        }
        rt.new_tasks(10, &builder);
        rt.schedule();

        let mut items = vec![ResourceDescriptorItem {
            name: "cpus".into(),
            kind: ResourceDescriptorKind::simple_indices(8),
        }];
        if let Some(gpus) = gpus {
            items.push(ResourceDescriptorItem {
                name: "gpus".into(),
                kind: ResourceDescriptorKind::simple_indices(gpus),
            });
        }
        let descriptor = ResourceDescriptor::new(items, Default::default());

        let r = compute_new_worker_query(
            rt.core(),
            &[WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true,
                descriptor,
                time_limit: None,
                max_sn_workers: 3,
                max_workers_per_allocation: 3,
                min_utilization: 0.0,
            }],
        );
        assert_eq!(r.single_node_workers_per_query, vec![out]);
    }
}

#[test]
fn test_query_unknown_do_not_add_extra() {
    let mut rt = TestEnv::new();
    rt.new_task_default();
    rt.new_task(&TaskBuilder::new().cpus(1).add_resource(1, 1));
    rt.new_task_default();
    rt.new_task(&TaskBuilder::new().cpus(1).add_resource(1, 1));

    let r = compute_new_worker_query(
        rt.core(),
        &[WorkerTypeQuery {
            cpu_memory_routing: None,
            allocation_task_time_range: None,
            partial: true,
            descriptor: ResourceDescriptor::simple_cpus(1),
            time_limit: None,
            max_sn_workers: 5,
            max_workers_per_allocation: 3,
            min_utilization: 0.0,
        }],
    );
    assert_eq!(r.single_node_workers_per_query, vec![2]);
}

#[test]
fn test_query_after_task_cancel() {
    let mut rt = TestEnv::new();
    let t1 = rt.new_task_cpus(10);
    rt.new_worker(&WorkerBuilder::new(1));
    rt.schedule();
    let mut comm = TestComm::new();
    on_cancel_tasks(rt.core(), &mut comm, &[t1]);
    let r = compute_new_worker_query(
        rt.core(),
        &[WorkerTypeQuery {
            cpu_memory_routing: None,
            allocation_task_time_range: None,
            partial: true,
            descriptor: ResourceDescriptor::new(Vec::new(), Default::default()),
            time_limit: None,
            max_sn_workers: 5,
            max_workers_per_allocation: 3,
            min_utilization: 0.0,
        }],
    );
    assert_eq!(r.single_node_workers_per_query, vec![0]);
}

fn cpu_memory_query(cpus: u32, large: bool, count: u32) -> WorkerTypeQuery {
    let mut resources = ResourceDescriptor::simple_cpus(cpus).resources;
    resources.push(ResourceDescriptorItem::sum(
        "mem",
        if large { cpus * 32000 } else { cpus * 4000 },
    ));
    resources.push(ResourceDescriptorItem::sum("worker/cpu", cpus));
    WorkerTypeQuery {
        descriptor: ResourceDescriptor::new(resources, Default::default()),
        partial: false,
        time_limit: Some(Duration::from_secs(72 * 3600)),
        allocation_task_time_range: Some(
            Duration::from_secs(24 * 3600)..Duration::from_secs(72 * 3600),
        ),
        cpu_memory_routing: Some(if large {
            CpuMemoryRouting::Large
        } else {
            CpuMemoryRouting::Base
        }),
        max_sn_workers: count,
        max_workers_per_allocation: 1,
        min_utilization: 0.5,
    }
}

#[test]
fn large_memory_allocation_inclusive_ratio_boundary() {
    for cpus in [6, 12, 16] {
        for memory in [cpus * 16 * 1024 - 1, cpus * 16 * 1024, cpus * 16 * 1024 + 1] {
            let mut rt = TestEnv::new();
            let mem = rt.new_named_resource("mem");
            let class = rt.new_named_resource("worker/cpu");
            rt.new_task(
                &TaskBuilder::new()
                    .cpus(cpus)
                    .add_resource(mem, memory)
                    .add_resource(class, 1)
                    .time_request(24 * 3600),
            );
            // Disable allocation utilization here to isolate routing at the boundary.
            let mut base = cpu_memory_query(192, false, 1);
            base.min_utilization = 0.0;
            let mut large = cpu_memory_query(48, true, 1);
            large.min_utilization = 0.0;
            let response = compute_new_worker_query(rt.core(), &[base, large]);
            let is_large = memory >= cpus * 16 * 1024;
            assert_eq!(
                response.single_node_workers_per_query,
                vec![u32::from(!is_large), u32::from(is_large)]
            );
        }
    }
}

#[test]
fn large_memory_allocation_fifty_percent_cpu_or_memory() {
    for (worker_cpus, cpus, memory, expected) in [
        (6, 1, 95999, 0),
        (6, 1, 96000, 1),
        (6, 1, 192000, 1),
        (12, 6, 100000, 1),
        (12, 5, 100000, 0),
        // Fractions must not be added: 25% CPU + 25% memory is insufficient.
        (24, 6, 192000, 0),
        (6, 1, 192001, 0),
    ] {
        let mut rt = TestEnv::new();
        let mem = rt.new_named_resource("mem");
        let class = rt.new_named_resource("worker/cpu");
        rt.new_task(
            &TaskBuilder::new()
                .cpus(cpus)
                .add_resource(mem, memory)
                .add_resource(class, 1)
                .time_request(24 * 3600),
        );
        let response =
            compute_new_worker_query(rt.core(), &[cpu_memory_query(worker_cpus, true, 1)]);
        assert_eq!(
            response.single_node_workers_per_query,
            vec![expected],
            "{cpus} CPUs / {memory} MiB"
        );
    }
}

#[test]
fn large_memory_allocation_counts_only_fitting_tasks() {
    let mut rt = TestEnv::new();
    let mem = rt.new_named_resource("mem");
    let class = rt.new_named_resource("worker/cpu");
    // The high-memory task cannot fit this worker. Its memory must not contribute.
    rt.new_task(
        &TaskBuilder::new()
            .cpus(1)
            .add_resource(mem, 768001)
            .add_resource(class, 1)
            .time_request(24 * 3600),
    );
    rt.new_task(
        &TaskBuilder::new()
            .cpus(1)
            .add_resource(mem, 192000)
            .add_resource(class, 1)
            .time_request(24 * 3600),
    );
    let response = compute_new_worker_query(rt.core(), &[cpu_memory_query(24, true, 1)]);
    assert_eq!(response.single_node_workers_per_query, vec![0]);
}

#[test]
fn large_memory_allocation_aggregates_eligible_memory_demand() {
    let mut rt = TestEnv::new();
    let mem = rt.new_named_resource("mem");
    let class = rt.new_named_resource("worker/cpu");
    rt.new_tasks(
        2,
        &TaskBuilder::new()
            .cpus(1)
            .add_resource(mem, 100000)
            .add_resource(class, 1)
            .time_request(24 * 3600),
    );
    let response = compute_new_worker_query(rt.core(), &[cpu_memory_query(12, true, 1)]);
    assert_eq!(response.single_node_workers_per_query, vec![1]);
}

#[test]
fn large_memory_allocation_base_tasks_cannot_trigger_or_fill_workers() {
    let mut rt = TestEnv::new();
    let mem = rt.new_named_resource("mem");
    let class = rt.new_named_resource("worker/cpu");
    rt.new_task(
        &TaskBuilder::new()
            .cpus(1)
            .add_resource(mem, 100000)
            .add_resource(class, 1)
            .time_request(24 * 3600),
    );
    rt.new_tasks(
        100,
        &TaskBuilder::new()
            .cpus(1)
            .add_resource(mem, 100)
            .add_resource(class, 1)
            .time_request(24 * 3600),
    );
    let response = compute_new_worker_query(rt.core(), &[cpu_memory_query(12, true, 3)]);
    assert_eq!(response.single_node_workers_per_query, vec![0]);
}

#[test]
fn large_memory_allocation_connected_workers_enforce_route_below_utilization_threshold() {
    let mut rt = TestEnv::new();
    let mem = rt.new_named_resource("mem");
    let class = rt.new_named_resource("worker/cpu");
    let large_worker = rt.new_worker(
        &WorkerBuilder::new(48)
            .res_sum("mem", 1536000)
            .res_sum("worker/cpu", 48)
            .group("cpu_large_quarter")
            .time_limit_s(3601),
    );
    let base_worker = rt.new_worker(
        &WorkerBuilder::new(192)
            .res_sum("mem", 766000)
            .res_sum("worker/cpu", 192)
            .group("cpu_base_full")
            .time_limit_s(3601),
    );
    let mut tasks = Vec::new();
    for (cpus, memory, large) in [
        (1, 95999, false),
        (1, 96000, true),
        (6, 98303, false),
        (6, 98304, true),
    ] {
        let id = rt.new_task(
            &TaskBuilder::new()
                .cpus(cpus)
                .add_resource(mem, memory)
                .add_resource(class, 1)
                .time_request(3600),
        );
        tasks.push((id, large));
    }
    rt.schedule();
    for (id, large) in tasks {
        let task = rt.core().get_task(id);
        assert!(task.is_assigned());
        assert_eq!(
            task.assigned_placement(&Default::default()).unwrap().0,
            if large { large_worker } else { base_worker }
        );
    }
}

#[test]
fn large_memory_allocation_connected_large_worker_never_backfills_base_tasks() {
    let mut rt = TestEnv::new();
    let mem = rt.new_named_resource("mem");
    let class = rt.new_named_resource("worker/cpu");
    rt.new_worker(
        &WorkerBuilder::new(48)
            .res_sum("mem", 1536000)
            .res_sum("worker/cpu", 48)
            .group("cpu_large_quarter")
            .time_limit_s(3601),
    );
    for memory in [100, 16384, 95999] {
        let task = rt.new_task(
            &TaskBuilder::new()
                .cpus(1)
                .add_resource(mem, memory)
                .add_resource(class, 1)
                .time_request(3600),
        );
        rt.schedule();
        assert!(!rt.core().get_task(task).is_assigned());
    }
}

#[test]
fn large_memory_allocation_missing_memory_is_base() {
    let mut rt = TestEnv::new();
    let class = rt.new_named_resource("worker/cpu");
    rt.new_task(
        &TaskBuilder::new()
            .cpus(24)
            .add_resource(class, 1)
            .time_request(24 * 3600),
    );
    let response = compute_new_worker_query(
        rt.core(),
        &[
            cpu_memory_query(48, false, 1),
            cpu_memory_query(48, true, 1),
        ],
    );
    assert_eq!(response.single_node_workers_per_query, vec![1, 0]);
}

#[test]
fn large_memory_allocation_connected_base_worker_rejects_large_task_that_fits() {
    let mut rt = TestEnv::new();
    let mem = rt.new_named_resource("mem");
    let class = rt.new_named_resource("worker/cpu");
    rt.new_worker(
        &WorkerBuilder::new(192)
            .res_sum("mem", 766000)
            .res_sum("worker/cpu", 192)
            .group("cpu_base_full"),
    );
    let task = rt.new_task(
        &TaskBuilder::new()
            .cpus(1)
            .add_resource(mem, 96000)
            .add_resource(class, 1),
    );
    rt.schedule();
    assert!(!rt.core().get_task(task).is_assigned());
}

#[test]
fn large_memory_allocation_below_floor_routes_to_base_and_triggers_by_memory() {
    for (memory, expected) in [(95999, vec![1, 0]), (96000, vec![0, 1])] {
        let mut rt = TestEnv::new();
        let mem = rt.new_named_resource("mem");
        let class = rt.new_named_resource("worker/cpu");
        rt.new_task(
            &TaskBuilder::new()
                .cpus(1)
                .add_resource(mem, memory)
                .add_resource(class, 1)
                .time_request(24 * 3600),
        );
        let mut base = cpu_memory_query(48, false, 1);
        base.descriptor
            .resources
            .iter_mut()
            .find(|r| r.name == "mem")
            .unwrap()
            .kind = ResourceDescriptorKind::Sum {
            size: 191500.into(),
        };
        let response = compute_new_worker_query(rt.core(), &[base, cpu_memory_query(6, true, 1)]);
        assert_eq!(response.single_node_workers_per_query, expected);
    }
}

/// A partial query completes undeclared resources as unbounded sums, which makes their scarcity
/// share nearly zero. The share stays strictly positive, so the probe of \S queries still
/// appears even when every resource a task asks for is undeclared.
#[test]
fn test_query_partial_probes_for_entirely_undeclared_resources() {
    let mut rt = TestEnv::new();
    rt.new_named_resource("gpus");
    rt.new_tasks(10, &TaskBuilder::new().cpus(1));
    rt.schedule();
    let r = compute_new_worker_query(
        rt.core(),
        &[WorkerTypeQuery {
            cpu_memory_routing: None,
            allocation_task_time_range: None,
            partial: true,
            // Declares only gpus; the cpus the tasks ask for are unknown until a worker connects.
            descriptor: ResourceDescriptor::new(
                vec![ResourceDescriptorItem {
                    name: "gpus".into(),
                    kind: ResourceDescriptorKind::simple_indices(8),
                }],
                Default::default(),
            ),
            time_limit: None,
            max_sn_workers: 3,
            max_workers_per_allocation: 1,
            min_utilization: 0.0,
        }],
    );
    assert_eq!(
        r.single_node_workers_per_query,
        vec![1],
        "one worker is asked for as a probe, not none and not all three"
    );
}

/// An unbounded completion lets one worker absorb any amount of undeclared demand.
///
/// A partial query fills in the resources the queue has not declared as unbounded sums. Two
/// things follow in the model: such a resource contributes a single unit to the global amount of
/// the objective rather than its numeric value, so a task that needs it keeps an ordinary weight;
/// and a worker whose free amount is unbounded gets no capacity row for it. Work that asks only
/// for undeclared resources therefore never needs a second worker, however much of it waits.
#[test]
fn test_query_partial_absorbs_undeclared_demand_on_one_worker() {
    let ask = |n_cpu_only: usize, n_gpu: usize| {
        let mut rt = TestEnv::new();
        rt.new_named_resource("gpus");
        if n_cpu_only > 0 {
            rt.new_tasks(n_cpu_only, &TaskBuilder::new().cpus(1));
        }
        if n_gpu > 0 {
            rt.new_tasks(n_gpu, &TaskBuilder::new().cpus(1).add_resource(1, 1));
        }
        rt.schedule();
        let r = compute_new_worker_query(
            rt.core(),
            &[WorkerTypeQuery {
                cpu_memory_routing: None,
                allocation_task_time_range: None,
                partial: true,
                descriptor: ResourceDescriptor::new(
                    vec![ResourceDescriptorItem {
                        name: "gpus".into(),
                        kind: ResourceDescriptorKind::simple_indices(8),
                    }],
                    Default::default(),
                ),
                time_limit: None,
                max_sn_workers: 3,
                max_workers_per_allocation: 1,
                min_utilization: 0.0,
            }],
        );
        r.single_node_workers_per_query[0]
    };
    // Sixteen tasks of one gpu each need two eight-gpu workers.
    assert_eq!(ask(0, 16), 2);
    // Ten thousand tasks that ask only for the undeclared resource add no worker: the first
    // one absorbs all of them.
    assert_eq!(ask(10_000, 16), 2);
    // On their own they are the probe of \S queries: exactly one worker, not none and not three.
    assert_eq!(ask(100, 0), 1);
}
