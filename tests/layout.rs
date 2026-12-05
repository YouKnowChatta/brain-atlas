use brain_atlas::layout::{Layout, LayoutNode};

const MAX_STEPS: usize = 5_000;

/// Two groups of six pages; a ring of links inside group 0, one link across.
fn graph() -> (Vec<LayoutNode>, Vec<(usize, usize)>) {
    let nodes = (0..12)
        .map(|i| LayoutNode {
            key: format!("folder{}/page-{i}", i / 6),
            group: i / 6,
        })
        .collect();
    let edges = vec![(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0), (2, 8)];
    (nodes, edges)
}

fn settled_layout(nodes: &[LayoutNode], edges: &[(usize, usize)]) -> Layout {
    let mut layout = Layout::new();
    layout.set_graph(nodes, edges);
    let steps = (0..MAX_STEPS).take_while(|_| !layout.step()).count();
    assert!(
        steps < MAX_STEPS,
        "layout did not settle in {MAX_STEPS} steps"
    );
    layout
}

fn positions(layout: &Layout) -> Vec<[f32; 2]> {
    (0..layout.len()).map(|i| layout.position(i)).collect()
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

#[test]
fn two_runs_give_identical_finite_positions() {
    let (nodes, edges) = graph();
    let first = positions(&settled_layout(&nodes, &edges));
    let second = positions(&settled_layout(&nodes, &edges));
    assert_eq!(first, second);
    assert!(first.iter().all(|p| p[0].is_finite() && p[1].is_finite()));
    for (i, a) in first.iter().enumerate() {
        for b in &first[i + 1..] {
            assert!(distance(*a, *b) > 1.0, "two nodes overlap at {a:?}");
        }
    }
}

#[test]
fn groups_form_separate_clusters() {
    let (nodes, _) = graph();
    let layout = settled_layout(&nodes, &[]);
    let centroid = |group: usize| {
        let members: Vec<[f32; 2]> = (0..12)
            .filter(|i| i / 6 == group)
            .map(|i| layout.position(i))
            .collect();
        let n = members.len() as f32;
        [
            members.iter().map(|p| p[0]).sum::<f32>() / n,
            members.iter().map(|p| p[1]).sum::<f32>() / n,
        ]
    };
    let centroids = [centroid(0), centroid(1)];
    for i in 0..12 {
        let own = i / 6;
        let p = layout.position(i);
        assert!(
            distance(p, centroids[own]) < distance(p, centroids[1 - own]),
            "node {i} sits nearer the other group"
        );
    }
}

#[test]
fn positions_survive_a_reload_keyed_by_path() {
    let (nodes, edges) = graph();
    let mut layout = settled_layout(&nodes, &edges);
    let before = layout.position(3);

    // A reload that adds a page and lists the nodes in a different order.
    let mut reloaded: Vec<LayoutNode> = nodes.iter().rev().cloned().collect();
    reloaded.push(LayoutNode {
        key: "folder0/new-page".into(),
        group: 0,
    });
    layout.set_graph(&reloaded, &[]);

    let moved_index = reloaded.iter().position(|n| n.key == nodes[3].key).unwrap();
    assert_eq!(layout.position(moved_index), before);
    assert!(!layout.step(), "a new page should wake the simulation");
}

#[test]
fn a_node_held_still_lets_the_layout_settle() {
    let (nodes, edges) = graph();
    let mut layout = settled_layout(&nodes, &edges);
    let held = [200.0, -150.0];
    layout.drag(0, held);
    assert!(!layout.step(), "moving a node should wake the simulation");

    // The UI calls drag every frame while the button stays down, moved or not.
    let steps = (0..MAX_STEPS)
        .take_while(|_| {
            layout.drag(0, held);
            !layout.step()
        })
        .count();
    assert!(
        steps < MAX_STEPS,
        "a node held still kept the layout running"
    );
    assert_eq!(layout.position(0), held);

    layout.drag(0, [210.0, -150.0]);
    assert!(!layout.step(), "moving it again should wake the simulation");
}
