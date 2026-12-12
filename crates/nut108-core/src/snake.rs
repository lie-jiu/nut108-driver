//! 主机侧 2D 贪吃蛇灯效引擎。
//!
//! 只推动游戏状态并渲染 130 颗逻辑灯：不打开 HID、不读文件、不取系统时间。
//! 网格来自 [`KeyLayout`] 的物理坐标——矩阵行列与实物位置不一致（方向键区会
//! 瞬移），不能拿来当 2D 坐标。渲染结果索引与流式协议一致：0–108 键、109–129
//! 前灯条锚点。

use std::collections::{BTreeMap, VecDeque};

use crate::layout::KeyLayout;
use crate::protocol::LOGICAL_LED_COUNT;

/// 键节点数。
const NODE_COUNT: usize = 109;
/// 前灯条锚点数。
const BAR_COUNT: usize = 21;
/// 宽键阈值：空格、Shift、Enter 这类一键占多位，只对应一颗灯，
/// 走上去会像瞬移，所以不参与贪吃蛇网格。
const MAX_KEY_WIDTH: f32 = 1.5;
/// 撞死后的红闪拍数。
const DEATH_TICKS: u8 = 3;
/// 巡游目标最多保留多少步，超时重选，避免一直朝一个被身体挡住的角落走。
const WANDER_LIMIT: u8 = 24;

/// 渲染参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnakeConfig {
    /// 身体色相 0–255。
    pub hue: u8,
    /// 饱和度 0–255。
    pub saturation: u8,
    /// 初始长度；至少 3，最多一整行。
    pub initial_len: usize,
    /// 随机种子；0 会被替换成固定非零值。
    pub seed: u64,
}

impl Default for SnakeConfig {
    fn default() -> Self {
        Self {
            hue: 100,
            saturation: 255,
            initial_len: 3,
            seed: 1,
        }
    }
}

/// 键位平面图。节点是键序 0..109，边表示物理相邻。
#[derive(Debug, Clone)]
struct SnakeGrid {
    neighbors: Vec<Vec<u8>>,
    /// 节点 → 逻辑灯索引。
    led_of: Vec<u8>,
    /// 按 `y` 分行、行内按 `x` 排序，重置时用来找一条连续的初始蛇身。
    rows: Vec<Vec<u8>>,
}

impl SnakeGrid {
    /// 从键位布局构图。宽键与孤立键不参与，图不连通时直接 panic——输入是本
    /// 仓库内嵌并校验过的 fixture，出错说明夹具被改坏了。
    ///
    /// # Panics
    ///
    /// 键数不是 109、或构图后存在不可达节点。
    fn from_layout(layout: &KeyLayout) -> Self {
        assert_eq!(layout.len(), NODE_COUNT, "贪吃蛇网格需要 109 颗键");
        let mut candidates: Vec<usize> = layout
            .keys
            .iter()
            .enumerate()
            .filter(|(_, key)| key.w <= MAX_KEY_WIDTH)
            .map(|(index, _)| index)
            .collect();

        // 先去掉宽键，再丢掉完全孤立的键（右侧 Ctrl 外侧那颗）。
        let (neighbors, kept) = loop {
            let (neighbors, kept) = build_neighbors(layout, &candidates);
            if kept.len() == candidates.len() {
                break (neighbors, kept);
            }
            candidates = kept;
        };

        let mut by_row: BTreeMap<i32, Vec<u8>> = BTreeMap::new();
        for (node, &key_index) in kept.iter().enumerate() {
            let key = &layout.keys[key_index];
            by_row
                .entry((key.y * 100.0).round() as i32)
                .or_default()
                .push(node as u8);
        }
        let mut rows: Vec<Vec<u8>> = by_row.into_values().collect();
        for row in &mut rows {
            row.sort_by(|a, b| {
                layout.keys[kept[*a as usize]]
                    .x
                    .total_cmp(&layout.keys[kept[*b as usize]].x)
            });
        }

        let grid = Self {
            neighbors,
            led_of: kept
                .iter()
                .map(|&index| layout.keys[index].logical_led.get() as u8)
                .collect(),
            rows,
        };
        grid.assert_connected();
        grid
    }

    fn len(&self) -> usize {
        self.neighbors.len()
    }

    fn assert_connected(&self) {
        let mut seen = vec![false; self.len()];
        let mut stack = vec![0u8];
        seen[0] = true;
        while let Some(node) = stack.pop() {
            for &next in &self.neighbors[node as usize] {
                if !seen[next as usize] {
                    seen[next as usize] = true;
                    stack.push(next);
                }
            }
        }
        assert!(seen.iter().all(|value| *value), "贪吃蛇网格必须连通");
        assert!(
            self.neighbors.iter().all(|list| !list.is_empty()),
            "贪吃蛇网格不能有孤立键"
        );
    }

    /// 避开 `blocked` 的最短路径（含起点与终点）。
    fn path(&self, start: u8, goal: u8, blocked: &[bool]) -> Option<Vec<u8>> {
        if start == goal {
            return Some(vec![start]);
        }
        let mut previous = vec![u8::MAX; self.len()];
        let mut queue = VecDeque::from([start]);
        previous[start as usize] = start;
        while let Some(node) = queue.pop_front() {
            for &next in &self.neighbors[node as usize] {
                if next == goal {
                    let mut path = vec![goal];
                    let mut cursor = node;
                    while cursor != start {
                        path.push(cursor);
                        cursor = previous[cursor as usize];
                    }
                    path.push(start);
                    path.reverse();
                    return Some(path);
                }
                if blocked[next as usize] || previous[next as usize] != u8::MAX {
                    continue;
                }
                previous[next as usize] = node;
                queue.push_back(next);
            }
        }
        None
    }

    /// 从 `start` 出发、不经过 `blocked` 的可达集合。
    fn reachable(&self, start: u8, blocked: &[bool]) -> Vec<bool> {
        let mut seen = vec![false; self.len()];
        seen[start as usize] = true;
        let mut stack = vec![start];
        while let Some(node) = stack.pop() {
            for &next in &self.neighbors[node as usize] {
                if !blocked[next as usize] && !seen[next as usize] {
                    seen[next as usize] = true;
                    stack.push(next);
                }
            }
        }
        seen
    }

    /// 从 `start` 出发、不经过 `blocked` 的最远空格；优先返回非叶子节点。
    ///
    /// 无苹果时用它选巡游目标：目标总在当前可达空间的另一端，蛇就不会贴着
    /// 尾巴在固定几格里绕圈。
    fn farthest_free(&self, start: u8, blocked: &[bool]) -> Option<u8> {
        let mut seen = vec![false; self.len()];
        seen[start as usize] = true;
        let mut queue = VecDeque::from([start]);
        let mut farthest = None;
        let mut last = None;
        while let Some(node) = queue.pop_front() {
            if node != start {
                last = Some(node);
                if self.neighbors[node as usize].len() >= 2 {
                    farthest = Some(node);
                }
            }
            for &next in &self.neighbors[node as usize] {
                if !blocked[next as usize] && !seen[next as usize] {
                    seen[next as usize] = true;
                    queue.push_back(next);
                }
            }
        }
        farthest.or(last)
    }

    /// 图上最短距离；不可达返回 `u32::MAX`。
    fn distance(&self, start: u8, goal: u8) -> u32 {
        if start == goal {
            return 0;
        }
        let mut distance = vec![u32::MAX; self.len()];
        let mut queue = VecDeque::from([start]);
        distance[start as usize] = 0;
        while let Some(node) = queue.pop_front() {
            for &next in &self.neighbors[node as usize] {
                if distance[next as usize] == u32::MAX {
                    distance[next as usize] = distance[node as usize] + 1;
                    if next == goal {
                        return distance[next as usize];
                    }
                    queue.push_back(next);
                }
            }
        }
        u32::MAX
    }
}

/// 在候选键上建图；返回邻接表与最终保留的键序（去掉孤立节点）。
fn build_neighbors(layout: &KeyLayout, candidates: &[usize]) -> (Vec<Vec<u8>>, Vec<usize>) {
    let key = |node: u8| &layout.keys[candidates[node as usize]];

    let mut by_row: BTreeMap<i32, Vec<u8>> = BTreeMap::new();
    for (node, &index) in candidates.iter().enumerate() {
        let item = &layout.keys[index];
        by_row
            .entry((item.y * 100.0).round() as i32)
            .or_default()
            .push(node as u8);
    }
    let mut rows: Vec<Vec<u8>> = by_row.into_values().collect();

    let mut neighbors = vec![Vec::new(); candidates.len()];
    for row in &mut rows {
        row.sort_by(|a, b| key(*a).x.total_cmp(&key(*b).x));
        for pair in row.windows(2) {
            let (left, right) = (key(pair[0]), key(pair[1]));
            if right.x - (left.x + left.w) <= 0.75 {
                connect(&mut neighbors, pair[0] as usize, pair[1] as usize);
            }
        }
    }
    for pair in rows.windows(2) {
        for &a in &pair[0] {
            for &b in &pair[1] {
                let (left, right) = (key(a), key(b));
                let overlap = (left.x + left.w).min(right.x + right.w) - left.x.max(right.x);
                // 只认水平重叠；不再用中心距兜底，避免斜着跨行“瞬移”。
                if overlap > 0.25 {
                    connect(&mut neighbors, a as usize, b as usize);
                }
            }
        }
    }

    let keep: Vec<usize> = (0..candidates.len())
        .filter(|&node| !neighbors[node].is_empty())
        .collect();
    if keep.len() == candidates.len() {
        return (neighbors, candidates.to_vec());
    }

    let mut remap = vec![u8::MAX; candidates.len()];
    for (new, &old) in keep.iter().enumerate() {
        remap[old] = new as u8;
    }
    let mut shrunk = vec![Vec::new(); keep.len()];
    for &old in &keep {
        for &next in &neighbors[old] {
            shrunk[remap[old] as usize].push(remap[next as usize]);
        }
    }
    (shrunk, keep.iter().map(|&node| candidates[node]).collect())
}

fn connect(neighbors: &mut [Vec<u8>], a: usize, b: usize) {
    let (a, b) = (a as u8, b as u8);
    if !neighbors[a as usize].contains(&b) {
        neighbors[a as usize].push(b);
    }
    if !neighbors[b as usize].contains(&a) {
        neighbors[b as usize].push(a);
    }
}

/// xorshift64*；不引入 rand 依赖，测试用固定 seed 复现。
#[derive(Debug, Clone)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    fn next(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value >> 12;
        value ^= value << 25;
        value ^= value >> 27;
        self.0 = value;
        value.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

/// 2D 贪吃蛇状态机。
#[derive(Debug, Clone)]
pub struct SnakeEffect {
    grid: SnakeGrid,
    /// 头在队首。
    body: VecDeque<u8>,
    /// 苹果所在节点；`None` 表示等用户点击放置。
    food: Option<u8>,
    config: SnakeConfig,
    rng: Rng,
    /// `Some(n)` 表示正在红闪，剩 `n` 拍后重开。
    dead_ticks: Option<u8>,
    /// 没有苹果时的巡游目标；`None` 表示还没选。
    wander: Option<u8>,
    /// 当前巡游目标已经走了多少步。
    wander_age: u8,
}

impl SnakeEffect {
    /// 建一条初始长度为 `config.initial_len` 的自动蛇。
    ///
    /// # Panics
    ///
    /// 布局不满足 [`SnakeGrid::from_layout`] 的前置条件。
    #[must_use]
    pub fn new(layout: &KeyLayout, config: SnakeConfig) -> Self {
        let grid = SnakeGrid::from_layout(layout);
        let mut effect = Self {
            grid,
            body: VecDeque::new(),
            food: None,
            config,
            rng: Rng::new(config.seed),
            dead_ticks: None,
            wander: None,
            wander_age: 0,
        };
        effect.reset();
        effect
    }

    /// 当前苹果的逻辑灯索引；`None` 表示还没放。
    #[must_use]
    pub fn food(&self) -> Option<u8> {
        self.food.map(|node| self.grid.led_of[node as usize])
    }

    /// 用户点击某颗键：把它变成苹果。键不在网格内（宽键/孤立键）或已被蛇身
    /// 占用时返回 `false`，当前苹果保持不变。
    pub fn set_food_led(&mut self, led: u8) -> bool {
        let Some(node) = self.grid.led_of.iter().position(|&item| item == led) else {
            return false;
        };
        let node = node as u8;
        if self.dead_ticks.is_some() || self.body.contains(&node) {
            return false;
        }
        self.food = Some(node);
        self.wander = None;
        self.wander_age = 0;
        true
    }

    /// 当前蛇身长度。
    #[must_use]
    pub fn length(&self) -> usize {
        self.body.len()
    }

    /// 推进一步；吃食、撞死、重开都在内部处理。
    pub fn step(&mut self) {
        if let Some(ticks) = self.dead_ticks {
            if ticks <= 1 {
                self.reset();
            } else {
                self.dead_ticks = Some(ticks - 1);
            }
            return;
        }

        // 没有苹果时朝可达空间的另一端巡游；不能停，也不能贴着自己的尾巴绕圈。
        if self.food.is_none() {
            self.wander_age = self.wander_age.saturating_add(1);
            if self.wander.is_none() || self.wander_age >= WANDER_LIMIT {
                self.pick_wander();
            }
        }

        let Some(next) = self.choose_move() else {
            self.dead_ticks = Some(DEATH_TICKS);
            return;
        };

        self.body.push_front(next);
        if self.food == Some(next) {
            // 苹果被吃掉后不自动刷新，先巡游等用户放下一颗。
            self.food = None;
            self.wander = None;
            self.wander_age = 0;
        } else {
            self.body.pop_back();
        }

        if self.body.len() == self.grid.len() {
            self.dead_ticks = Some(DEATH_TICKS);
        }
    }

    /// 渲染 130 颗逻辑灯：0–108 键，109–129 前灯条。
    #[must_use]
    pub fn render(&self) -> [[u8; 3]; LOGICAL_LED_COUNT as usize] {
        let mut frame = [[0u8; 3]; LOGICAL_LED_COUNT as usize];
        if let Some(ticks) = self.dead_ticks {
            // 只闪蛇身，不铺满整块键盘：奇数拍熄灭、偶数拍暗红。
            if ticks % 2 == 0 {
                let red = hsv_to_rgb(0, 255, 180);
                for &node in &self.body {
                    frame[self.grid.led_of[node as usize] as usize] = red;
                }
            }
            return frame;
        }

        let length = self.body.len().max(1);
        for (index, &node) in self.body.iter().enumerate() {
            let color = if index == 0 {
                hsv_to_rgb(
                    self.config.hue.wrapping_add(20),
                    self.config.saturation,
                    255,
                )
            } else {
                let value = (150 + 105 * (length - index) / length) as u8;
                hsv_to_rgb(self.config.hue, self.config.saturation, value)
            };
            frame[self.grid.led_of[node as usize] as usize] = color;
        }

        if let Some(food) = self.food {
            frame[self.grid.led_of[food as usize] as usize] = hsv_to_rgb(0, 255, 255);
        }

        let filled = (length * BAR_COUNT).div_ceil(self.grid.len());
        let bar = hsv_to_rgb(self.config.hue, self.config.saturation, 200);
        for pixel in frame
            .iter_mut()
            .skip(NODE_COUNT)
            .take(filled.min(BAR_COUNT))
        {
            *pixel = bar;
        }
        frame
    }

    fn reset(&mut self) {
        self.dead_ticks = None;
        self.food = None;
        self.wander = None;
        self.wander_age = 0;
        let row = self
            .grid
            .rows
            .iter()
            .max_by_key(|row| row.len())
            .expect("网格至少有一行");
        let target = self.config.initial_len.clamp(3, row.len());
        let start = (row.len() - target) / 2;
        self.body = row[start..start + target].iter().rev().copied().collect();
    }

    /// 随机放一颗苹果；只给没有点击界面的 CLI 演示用，GUI 走 [`Self::set_food_led`]。
    pub fn place_random_food(&mut self) {
        let Some(&head) = self.body.front() else {
            return;
        };
        let mut blocked = vec![false; self.grid.len()];
        for &node in &self.body {
            blocked[node as usize] = true;
        }
        let reachable = self.grid.reachable(head, &blocked);
        let free: Vec<u8> = (0..self.grid.len() as u8)
            .filter(|node| !blocked[*node as usize] && reachable[*node as usize])
            .collect();
        // 优先放在三岔以上的位置，别把食物塞进死胡同——吃了容易被堵住。
        let roomy: Vec<u8> = free
            .iter()
            .copied()
            .filter(|node| self.grid.neighbors[*node as usize].len() >= 3)
            .collect();
        let pool = if roomy.is_empty() { &free } else { &roomy };
        self.food = if pool.is_empty() {
            None
        } else {
            Some(pool[self.rng.below(pool.len())])
        };
    }

    /// 没有苹果时选一个巡游目标：当前可达空间里最远的非叶子节点。
    fn pick_wander(&mut self) {
        self.wander_age = 0;
        let Some(&head) = self.body.front() else {
            self.wander = None;
            return;
        };
        let mut blocked = vec![false; self.grid.len()];
        for (index, &node) in self.body.iter().enumerate() {
            if index + 1 == self.body.len() {
                continue;
            }
            blocked[node as usize] = true;
        }
        self.wander = self.grid.farthest_free(head, &blocked);
    }

    fn choose_move(&self) -> Option<u8> {
        let head = *self.body.front()?;
        let neck = (self.body.len() >= 2).then(|| self.body[1]);

        let mut blocked = vec![false; self.grid.len()];
        for (index, &node) in self.body.iter().enumerate() {
            if index + 1 == self.body.len() {
                continue;
            }
            blocked[node as usize] = true;
        }

        if let Some(goal) = self.food.or(self.wander)
            && let Some(path) = self.grid.path(head, goal, &blocked)
            && path.len() >= 2
        {
            let candidate = path[1];
            if self.is_safe(candidate) {
                return Some(candidate);
            }
        }

        let tail = *self.body.back()?;
        let mut options: Vec<u8> = self.grid.neighbors[head as usize]
            .iter()
            .copied()
            .filter(|&node| !blocked[node as usize] && Some(node) != neck)
            .collect();
        // 路被自己的身体挡住时，朝目标（苹果/巡游点）靠近，而不是绕着尾巴转。
        // 图距离忽略身体，只用来提供方向。
        match self.food.or(self.wander) {
            Some(goal) => options.sort_by_key(|&node| self.grid.distance(node, goal)),
            None => options.sort_by_key(|&node| std::cmp::Reverse(self.grid.distance(node, tail))),
        }

        let mut fallback = None;
        for &candidate in &options {
            fallback.get_or_insert(candidate);
            if self.is_safe(candidate) {
                return Some(candidate);
            }
        }
        fallback
    }

    /// 走到 `candidate` 之后，头所在的可达空格要装得下整条蛇。
    ///
    /// 旧实现要求「头立刻能碰到尾巴」，长蛇在空旷键区里也经常被判死，于是
    /// 放着苹果不吃、改走离尾巴最远的一步，最后变成固定回路。按可达空间大小
    /// 判断既不会自杀，也不会因为尾巴暂时被身体挡住就拒绝前进。
    fn is_safe(&self, candidate: u8) -> bool {
        let eating = self.food == Some(candidate);
        let mut body = Vec::with_capacity(self.body.len() + 1);
        body.push(candidate);
        body.extend(self.body.iter().copied());
        if !eating {
            body.pop();
        }
        let mut blocked = vec![false; self.grid.len()];
        for &node in &body[..body.len() - 1] {
            blocked[node as usize] = true;
        }
        let reachable = self.grid.reachable(candidate, &blocked);
        reachable.iter().filter(|node| **node).count() >= body.len()
    }
}

/// HSV（各分量 0–255）转 RGB。
#[must_use]
pub fn hsv_to_rgb(h: u8, s: u8, v: u8) -> [u8; 3] {
    if s == 0 {
        return [v, v, v];
    }
    let hue = u16::from(h) * 6;
    let sector = (hue / 256) as u8;
    let fraction = hue % 256;
    let value = u16::from(v);
    let saturation = u16::from(s);
    let p = value * (255 - saturation) / 255;
    let q = value * (255 - saturation * fraction / 255) / 255;
    let t = value * (255 - saturation * (255 - fraction) / 255) / 255;
    let (p, q, t) = (p as u8, q as u8, t as u8);
    match sector {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Nut108Layout;

    fn layout() -> KeyLayout {
        let parsed =
            Nut108Layout::from_json(include_str!("../../../fixtures/layout/nut108-layout.json"))
                .expect("fixture 可解析");
        parsed.key_layout().expect("布局可生成")
    }

    fn effect(seed: u64) -> SnakeEffect {
        SnakeEffect::new(
            &layout(),
            SnakeConfig {
                hue: 100,
                saturation: 255,
                initial_len: 3,
                seed,
            },
        )
    }

    /// 找一颗没被蛇身占用的键，返回逻辑灯索引。
    fn free_led(effect: &SnakeEffect) -> u8 {
        (0..effect.grid.len())
            .find(|&node| !effect.body.contains(&(node as u8)))
            .map(|node| effect.grid.led_of[node])
            .expect("网格里应有空位")
    }

    #[test]
    fn grid_excludes_wide_keys_and_stays_connected() {
        let effect = effect(7);
        // 109 键去掉 7 个宽键和 1 个孤立键。
        assert_eq!(effect.grid.len(), 101);
        assert_eq!(effect.grid.led_of.len(), 101);
        assert!(effect.grid.neighbors.iter().all(|list| !list.is_empty()));
        // 空格（逻辑灯 99）只对应一颗灯，不参与游戏图。
        assert!(!effect.grid.led_of.contains(&99));
    }

    #[test]
    fn body_stays_legal_over_many_steps() {
        let mut effect = effect(42);
        for _ in 0..500 {
            // 没有苹果时蛇会原地等待，先补一颗才能持续验证移动。
            if effect.food().is_none() {
                effect.place_random_food();
            }
            effect.step();
            let body: Vec<u8> = effect.body.iter().copied().collect();
            let unique: std::collections::BTreeSet<u8> = body.iter().copied().collect();
            assert_eq!(unique.len(), body.len(), "身体节点不能重复");
            for pair in body.windows(2) {
                assert!(
                    effect.grid.neighbors[pair[0] as usize].contains(&pair[1]),
                    "身体节点必须相邻"
                );
            }
        }
    }

    #[test]
    fn idle_snake_roams_without_tight_loops() {
        let mut effect = effect(7);
        let mut visited = std::collections::BTreeSet::new();
        for _ in 0..400 {
            effect.step();
            visited.insert(*effect.body.front().expect("蛇身非空"));
            let body: Vec<u8> = effect.body.iter().copied().collect();
            for pair in body.windows(2) {
                assert!(
                    effect.grid.neighbors[pair[0] as usize].contains(&pair[1]),
                    "身体节点必须相邻"
                );
            }
        }
        // 没有苹果也要一直动，但不能在固定几格里绕圈。
        assert!(visited.len() > 20, "巡游范围太小：{} 个位置", visited.len());
    }

    #[test]
    fn render_lights_body_food_and_bar() {
        let mut effect = effect(9);
        assert!(effect.set_food_led(free_led(&effect)));
        let frame = effect.render();
        let lit = (0..effect.grid.len())
            .filter(|&node| frame[effect.grid.led_of[node] as usize] != [0, 0, 0])
            .count();
        assert_eq!(lit, effect.body.len() + 1, "键区应是身体 + 一颗食物");

        let filled = (effect.body.len() * BAR_COUNT).div_ceil(effect.grid.len());
        for index in 0..BAR_COUNT {
            let lit = frame[NODE_COUNT + index] != [0, 0, 0];
            assert_eq!(lit, index < filled, "前灯条应按长度填充");
        }
    }

    #[test]
    fn death_flashes_only_the_body() {
        let mut effect = effect(3);
        effect.dead_ticks = Some(2);
        let frame = effect.render();
        let lit = (0..effect.grid.len())
            .filter(|&node| frame[effect.grid.led_of[node] as usize] != [0, 0, 0])
            .count();
        assert_eq!(lit, effect.body.len(), "死亡只闪蛇身，不铺满键盘");
        assert!(frame[NODE_COUNT..].iter().all(|pixel| *pixel == [0, 0, 0]));
    }

    #[test]
    fn food_only_appears_after_a_click() {
        let mut effect = effect(5);
        assert_eq!(effect.food(), None, "启动时不应自动生成苹果");
        let before = effect.length();
        for _ in 0..50 {
            effect.step();
        }
        assert_eq!(effect.length(), before, "没有苹果时不应变长");
        assert_eq!(effect.food(), None);

        // 蛇身所在键与宽键（空格 99）都不能放苹果。
        let head_led = effect.grid.led_of[*effect.body.front().expect("蛇身非空") as usize];
        assert!(!effect.set_food_led(head_led));
        assert!(!effect.set_food_led(99));

        let led = free_led(&effect);
        assert!(effect.set_food_led(led));
        assert_eq!(effect.food(), Some(led));
    }

    #[test]
    fn long_snake_chases_food_instead_of_circling() {
        // 先把蛇养长（用户实际会喂到十几节）。
        let mut effect = effect(42);
        let mut steps = 0;
        while effect.length() < 14 && steps < 5000 {
            if effect.food().is_none() {
                effect.place_random_food();
            }
            effect.step();
            steps += 1;
        }
        assert!(
            effect.length() >= 14,
            "未能养到 14 节，实际 {}",
            effect.length()
        );

        // 两轮：先放当前可达空间最远端（右侧死角），再放用户实际按的 W。
        for round in 0..2 {
            let target = if round == 0 {
                let head = *effect.body.front().expect("蛇身非空");
                let mut blocked = vec![false; effect.grid.len()];
                for (index, &node) in effect.body.iter().enumerate() {
                    if index + 1 == effect.body.len() {
                        continue;
                    }
                    blocked[node as usize] = true;
                }
                effect.grid.farthest_free(head, &blocked).expect("有空格")
            } else {
                42
            };
            let led = effect.grid.led_of[target as usize];
            effect.food = None;
            if !effect.set_food_led(led) {
                continue; // 蛇身正好压在目标键上，这一轮跳过
            }
            let before = effect.length();
            let mut ate = false;
            for _ in 0..300 {
                effect.step();
                if effect.length() > before {
                    ate = true;
                    break;
                }
                if effect.food.is_none() {
                    break;
                }
            }
            assert!(ate, "第 {round} 轮放苹果后蛇仍在绕圈");
        }
    }

    #[test]
    fn eating_grows_the_snake() {
        let mut effect = effect(11);
        let before = effect.length();
        effect.place_random_food();
        for _ in 0..300 {
            effect.step();
            if effect.length() > before {
                return;
            }
        }
        panic!("蛇在多步内没有吃到食物");
    }

    #[test]
    fn ai_keeps_progressing_and_rarely_dies() {
        let mut effect = effect(42);
        let mut max_len = 0;
        let mut dead_frames = 0;
        for _ in 0..2000 {
            // 模拟用户不断点击放苹果。
            if effect.food().is_none() {
                effect.place_random_food();
            }
            effect.step();
            max_len = max_len.max(effect.length());
            dead_frames += usize::from(effect.dead_ticks.is_some());
        }
        // 回归：早先版本会绕着“不敢吃”的食物打转，长度卡在 5。
        assert!(max_len >= 20, "蛇应能持续吃到食物，实际最长 {max_len}");
        assert!(
            dead_frames < 100,
            "死亡红闪不应占主导，实际 {dead_frames}/2000"
        );
    }

    #[test]
    fn hsv_endpoints() {
        assert_eq!(hsv_to_rgb(0, 255, 255), [255, 0, 0]);
        assert_eq!(hsv_to_rgb(0, 0, 128), [128, 128, 128]);
    }
}
