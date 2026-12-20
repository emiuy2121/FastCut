use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Ease {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Hold,
    Overshoot,
    Bounce,
}

impl Ease {
    pub const ALL: [Ease; 7] = [
        Ease::Linear,
        Ease::EaseIn,
        Ease::EaseOut,
        Ease::EaseInOut,
        Ease::Hold,
        Ease::Overshoot,
        Ease::Bounce,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Ease::Linear => "Linear",
            Ease::EaseIn => "Ease In",
            Ease::EaseOut => "Ease Out",
            Ease::EaseInOut => "Ease In/Out",
            Ease::Hold => "Hold",
            Ease::Overshoot => "Overshoot",
            Ease::Bounce => "Bounce",
        }
    }

    /// Maps linear progress 0..1 to eased progress.
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Ease::Linear => t,
            Ease::EaseIn => t * t * t,
            Ease::EaseOut => 1.0 - (1.0 - t).powi(3),
            Ease::EaseInOut => t * t * (3.0 - 2.0 * t),
            Ease::Hold => {
                if t >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Ease::Overshoot => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
            Ease::Bounce => {
                let n1 = 7.5625;
                let d1 = 2.75;
                if t < 1.0 / d1 {
                    n1 * t * t
                } else if t < 2.0 / d1 {
                    let t = t - 1.5 / d1;
                    n1 * t * t + 0.75
                } else if t < 2.5 / d1 {
                    let t = t - 2.25 / d1;
                    n1 * t * t + 0.9375
                } else {
                    let t = t - 2.625 / d1;
                    n1 * t * t + 0.984375
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Key {
    pub t: f32,
    pub v: f32,
    /// Easing used for the segment that starts at this key.
    pub ease: Ease,
}

/// An animatable scalar property. With no keys it is a constant `value`.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Prop {
    pub value: f32,
    pub keys: Vec<Key>,
}

impl Prop {
    pub fn new(value: f32) -> Self {
        Self { value, keys: Vec::new() }
    }

    pub fn animated(&self) -> bool {
        !self.keys.is_empty()
    }

    pub fn eval(&self, t: f32) -> f32 {
        let k = &self.keys;
        match k.len() {
            0 => self.value,
            1 => k[0].v,
            _ => {
                if t <= k[0].t {
                    return k[0].v;
                }
                let last = k[k.len() - 1];
                if t >= last.t {
                    return last.v;
                }
                let i = k.partition_point(|key| key.t <= t) - 1;
                let (a, b) = (k[i], k[i + 1]);
                let span = (b.t - a.t).max(1e-6);
                a.v + (b.v - a.v) * a.ease.apply((t - a.t) / span)
            }
        }
    }

    pub fn key_index_at(&self, t: f32, eps: f32) -> Option<usize> {
        self.keys.iter().position(|k| (k.t - t).abs() <= eps)
    }

    /// Insert or overwrite a key at `t`.
    pub fn set_key(&mut self, t: f32, v: f32, ease: Ease) {
        if let Some(i) = self.key_index_at(t, 1e-4) {
            self.keys[i].v = v;
        } else {
            let i = self.keys.partition_point(|k| k.t < t);
            self.keys.insert(i, Key { t, v, ease });
        }
        self.value = v;
    }

    /// Edit the property at time `t`: auto-keys when animated, otherwise sets the constant.
    pub fn edit(&mut self, t: f32, v: f32) {
        if self.animated() {
            let ease = self
                .key_index_at(t, 1e-4)
                .map(|i| self.keys[i].ease)
                .unwrap_or_default();
            self.set_key(t, v, ease);
        } else {
            self.value = v;
        }
    }

    pub fn move_key(&mut self, i: usize, new_t: f32) {
        if i < self.keys.len() {
            let mut k = self.keys.remove(i);
            k.t = new_t.max(0.0);
            let j = self.keys.partition_point(|x| x.t < k.t);
            self.keys.insert(j, k);
        }
    }

    pub fn toggle_animation(&mut self, t: f32) {
        if self.animated() {
            self.value = self.eval(t);
            self.keys.clear();
        } else {
            let v = self.value;
            self.set_key(t, v, Ease::EaseInOut);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eval_interpolates_and_clamps() {
        let mut p = Prop::new(0.0);
        p.set_key(0.0, 0.0, Ease::Linear);
        p.set_key(2.0, 10.0, Ease::Linear);
        assert_eq!(p.eval(-1.0), 0.0);
        assert!((p.eval(1.0) - 5.0).abs() < 1e-5);
        assert_eq!(p.eval(5.0), 10.0);
    }

    #[test]
    fn hold_steps() {
        let mut p = Prop::new(0.0);
        p.set_key(0.0, 1.0, Ease::Hold);
        p.set_key(1.0, 2.0, Ease::Linear);
        assert_eq!(p.eval(0.9), 1.0);
        assert_eq!(p.eval(1.0), 2.0);
    }

    #[test]
    fn edit_autokeys_when_animated() {
        let mut p = Prop::new(1.0);
        p.edit(0.5, 3.0);
        assert!(!p.animated());
        p.toggle_animation(0.0);
        p.edit(1.0, 7.0);
        assert_eq!(p.keys.len(), 2);
        assert_eq!(p.eval(1.0), 7.0);
    }

    #[test]
    fn ease_endpoints() {
        for e in Ease::ALL {
            assert!((e.apply(0.0)).abs() < 1e-4, "{e:?}");
            assert!((e.apply(1.0) - 1.0).abs() < 1e-4, "{e:?}");
        }
    }
}
