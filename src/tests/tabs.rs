use crate::tabs::{Direction, Rect, Tab, tab_widths};

const AREA: Rect = Rect { x: 0.0, y: 0.0, width: 801.0, height: 401.0 };

/// 1 on the left, 2 above 3 on the right.
fn three_panes() -> Tab {
    let mut tab = Tab::new(1, 1);
    tab.insert(Tab::new(2, 2), 1, Direction::Right);
    tab.insert(Tab::new(3, 3), 2, Direction::Down);
    tab
}

#[test]
fn splits_share_the_space() {
    let tab = three_panes();
    let (panes, dividers) = tab.layout(AREA);
    assert_eq!(panes, [
        (1, Rect::new(0.0, 0.0, 400.0, 401.0)),
        (2, Rect::new(401.0, 0.0, 400.0, 200.0)),
        (3, Rect::new(401.0, 201.0, 400.0, 200.0)),
    ]);
    assert_eq!(dividers.len(), 2);
    assert_eq!(tab.focused, 3);
}

#[test]
fn focus_moves_to_the_neighbor() {
    let mut tab = three_panes();
    assert_eq!(tab.neighbor(Direction::Up, AREA), Some(2));
    assert_eq!(tab.neighbor(Direction::Left, AREA), Some(1));
    assert_eq!(tab.neighbor(Direction::Right, AREA), None);
    tab.focused = 1;
    tab.move_divider(&[true], Some((0.0, 100.0)), AREA);
    assert_eq!(tab.neighbor(Direction::Right, AREA), Some(3));
}

#[test]
fn closing_a_pane_gives_its_space_to_the_one_beside_it() {
    let mut tab = three_panes();
    tab.remove(3);
    assert_eq!((tab.panes(), tab.focused), (vec![1, 2], 2));
    assert_eq!(tab.rect(2, AREA).height, 401.0);
    let mut tab = three_panes();
    tab.focused = 1;
    tab.remove(1);
    assert_eq!((tab.panes(), tab.focused), (vec![2, 3], 2));
    assert_eq!(tab.rect(2, AREA), Rect::new(0.0, 0.0, 801.0, 200.0));
}

#[test]
fn dividers_leave_room_for_both_sides() {
    let mut tab = three_panes();
    tab.move_divider(&[], Some((5.0, 0.0)), AREA);
    assert_eq!(tab.rect(1, AREA).width, 100.0);
    tab.move_divider(&[], Some((790.0, 0.0)), AREA);
    assert_eq!(tab.rect(2, AREA).width, 100.0);
    assert!(!tab.can_split(2, Direction::Right, AREA));
    assert!(tab.can_split(2, Direction::Down, AREA));
    tab.move_divider(&[], None, AREA);
    assert_eq!(tab.rect(1, AREA).width, 400.0);
}

#[test]
fn only_the_longest_tabs_shrink() {
    assert_eq!(tab_widths(&[50.0, 200.0, 100.0], 400.0), [50.0, 200.0, 100.0]);
    assert_eq!(tab_widths(&[50.0, 200.0, 180.0], 250.0), [50.0, 100.0, 100.0]);
}

#[test]
fn the_nearest_side_is_measured_by_share() {
    let wide = Rect::new(100.0, 0.0, 400.0, 100.0);
    assert_eq!(wide.nearest_side(140.0, 50.0), Direction::Left);
    assert_eq!(wide.nearest_side(300.0, 90.0), Direction::Down);
    assert_eq!(wide.half(Direction::Right), Rect::new(300.0, 0.0, 200.0, 100.0));
}
