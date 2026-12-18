#![allow(dead_code)]

fn binomial_tail(n: usize, k: usize) -> f64 {
    let mut coefficient = 1.0f64;
    let mut sum = 0.0f64;
    for i in 0..=k {
        if i > 0 {
            coefficient = coefficient * (n - i + 1) as f64 / i as f64;
        }
        sum += coefficient;
    }
    sum / 2f64.powi(n as i32)
}

pub fn sign_test(positive: usize, n: usize) -> f64 {
    if n == 0 {
        return 1.0;
    }
    let k = positive.min(n - positive);
    (2.0 * binomial_tail(n, k)).min(1.0)
}

pub fn wilcoxon(differences: &[f64]) -> f64 {
    let mut nonzero: Vec<f64> = differences.iter().copied().filter(|d| *d != 0.0 && !d.is_nan()).collect();
    let n = nonzero.len();
    if n == 0 {
        return 1.0;
    }
    nonzero.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    let mut doubled = vec![0usize; n];
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && nonzero[j + 1].abs() == nonzero[i].abs() {
            j += 1;
        }
        for rank in doubled.iter_mut().take(j + 1).skip(i) {
            *rank = i + j + 2;
        }
        i = j + 1;
    }
    let observed: usize = nonzero.iter().zip(&doubled).filter(|(d, _)| **d > 0.0).map(|(_, r)| *r).sum();
    let total: usize = doubled.iter().sum();
    let mut counts = vec![0f64; total + 1];
    counts[0] = 1.0;
    for rank in &doubled {
        for s in (*rank..=total).rev() {
            counts[s] += counts[s - rank];
        }
    }
    let all = 2f64.powi(n as i32);
    let below: f64 = counts[..=observed].iter().sum::<f64>() / all;
    let above: f64 = counts[observed..].iter().sum::<f64>() / all;
    (2.0 * below.min(above)).min(1.0)
}

pub fn median(values: &[f64]) -> f64 {
    let mut sorted: Vec<f64> = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    if n == 0 {
        f64::NAN
    } else if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    }
}

pub fn fit(points: &[(f64, f64)]) -> (f64, f64, f64) {
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = points.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let residual = points.iter().map(|p| (p.1 - intercept - slope * p.0).abs()).fold(0.0, f64::max);
    (intercept, slope, residual)
}
