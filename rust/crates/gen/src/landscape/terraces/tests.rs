use super::{bend, crossing};

#[test]
fn shared_edges_and_diagonal_endpoints_agree_in_both_directions() {
    for w in 1..=10 {
        for h in 1..=10 {
            let a = (0, h);
            let b = (w, 0);
            let mut back = bend(b, a);
            back.reverse();
            let path = bend(a, b);
            assert_eq!(path, back);
            for edge in path.windows(2) {
                let (dx, dy) = (edge[1].0 - edge[0].0, edge[1].1 - edge[0].1);
                assert!(dx == 0 || dy == 0 || dx.abs() == dy.abs());
            }
            for b in [(w, h), (0, 0)] {
                assert_eq!(crossing(a, b, -5, 5, 0), crossing(b, a, 5, -5, 0));
            }
        }
    }
}

