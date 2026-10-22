use bij_{{lib_name}}::{{MainType}};

fn main() -> Result<(), bij_{{lib_name}}::Error> {
    let instance = {{MainType}}::new({{params}})?;
    println!("Created: {}", instance);
    Ok(())
}