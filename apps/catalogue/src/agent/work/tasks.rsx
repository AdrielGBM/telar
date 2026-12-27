[logic]
use crate::agent::work::task::{TaskProps, task};

use super::timeline::{CALL, READ, TESTS, Work};

pub struct Props {
    pub work: Work,
}

let work = props.work;

[view]
activity
    task label:t!("tasks.find") file:"src/handles.rs" line:42 step:t!("tasks.find_step") standing:(work.standing(READ))
    task label:t!("tasks.change") file:"src/handles.rs" line:48 step:t!("tasks.change_step") standing:(work.standing(CALL))
    task label:t!("tasks.cover") file:"src/handles.test.rs" line:31 step:t!("tasks.cover_step") standing:(work.standing(TESTS))
