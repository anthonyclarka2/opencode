//! Read-only DAG lens helpers: node detail plus edge/cycle summary without traversing loops.

use serde_json::Value;

use crate::model::{array, flag, text};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DagEdgeView {
    pub from: String,
    pub to: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DagNodeView {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub label: String,
    pub state: String,
    pub phase: String,
    pub cyclic: bool,
    pub missing: bool,
    pub layer: i64,
    pub row: i64,
    pub review_state: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DagGraphView {
    pub project: String,
    pub nodes: Vec<DagNodeView>,
    pub edges: Vec<DagEdgeView>,
    pub cycles: Vec<Vec<String>>,
    pub cyclic: Vec<String>,
    pub issues: Vec<String>,
}

fn parse_graph(value: &Value) -> DagGraphView {
    let nodes = array(value, "nodes")
        .iter()
        .map(|node| DagNodeView {
            id: text(node, "id").to_owned(),
            kind: text(node, "type").to_owned(),
            title: text(node, "title").to_owned(),
            label: text(node, "label").to_owned(),
            state: text(node, "state").to_owned(),
            phase: text(node, "phase").to_owned(),
            cyclic: flag(node, "cyclic"),
            missing: flag(node, "missing"),
            layer: node.get("layer").and_then(Value::as_i64).unwrap_or(0),
            row: node.get("row").and_then(Value::as_i64).unwrap_or(0),
            review_state: text(node, "reviewState").to_owned(),
        })
        .collect();
    let edges = array(value, "edges")
        .iter()
        .map(|edge| DagEdgeView {
            from: text(edge, "from").to_owned(),
            to: text(edge, "to").to_owned(),
            kind: text(edge, "kind").to_owned(),
        })
        .collect();
    let cycles = array(value, "cycles")
        .iter()
        .filter_map(Value::as_array)
        .map(|cycle| {
            cycle
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .collect();
    let cyclic = array(value, "cyclic")
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let issues = array(value, "issues")
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    DagGraphView {
        project: text(value, "project").to_owned(),
        nodes,
        edges,
        cycles,
        cyclic,
        issues,
    }
}

pub fn graphs(snapshot: &Value) -> Vec<DagGraphView> {
    array(snapshot, "dags").iter().map(parse_graph).collect()
}

pub fn graph_for<'a>(graphs: &'a [DagGraphView], project: &str) -> Option<&'a DagGraphView> {
    graphs.iter().find(|g| g.project == project)
}

pub fn node_in<'a>(graph: &'a DagGraphView, id: &str) -> Option<&'a DagNodeView> {
    graph.nodes.iter().find(|n| n.id == id)
}

pub fn text_summary(graph: &DagGraphView) -> String {
    let mut out = String::new();
    for node in &graph.nodes {
        let phase = if node.phase.is_empty() {
            String::new()
        } else {
            format!(" [phase {}]", node.phase)
        };
        let cyclic = if node.cyclic { " (cyclic)" } else { "" };
        let missing = if node.missing { " (missing)" } else { "" };
        out.push_str(&format!(
            "{} {} — {} · {}{}{}{}\n",
            node.kind, node.id, node.label, node.state, cyclic, missing, phase
        ));
        let _ = &node.title;
        let _ = node.review_state;
    }
    for edge in &graph.edges {
        out.push_str(&format!("  {} -> {} ({})\n", edge.from, edge.to, edge.kind));
    }
    if !graph.cycles.is_empty() {
        out.push_str("Cycles:\n");
        for cycle in &graph.cycles {
            out.push_str(&format!("  {}\n", cycle.join(" -> ")));
        }
    }
    if !graph.issues.is_empty() {
        out.push_str("Issues:\n");
        for issue in &graph.issues {
            out.push_str(&format!("  {}\n", issue));
        }
    }
    out
}
