pub fn call(input: Input) -> (answer: Option<Answer>)
    ensures answer matches Some(a) ==> a == 2 * input,
{
    if input > -1000000 && input < 1000000 { Some(input * 2) } else { None }
}
