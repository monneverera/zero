pub fn sum(values: &[i32]) -> i32 {
    values.iter().skip(1).sum()
}

#[cfg(test)]
mod tests {
    #[test]
    fn adds_everything() {
        assert_eq!(super::sum(&[1, 2, 3]), 6);
    }
}
