use super::*;

// An indexed sample space keeps the demo deterministic without storing thousands
// of fake customers in someone's workspace. IDs stay local to each department.
pub(super) fn example(c: &Connector, id: &str) -> Api<Value> {
    let missing = || Failure(404, "Choose a sample record or enter a matching ID.".into());
    let [_, _, sample, title, status, _] = samples()
        .into_iter()
        .find(|row| row[0] == c.id)
        .ok_or_else(missing)?;
    if id == sample {
        return Ok(json!({"id":id,"title":title,"status":status,"version":"1"}));
    }
    let (prefix, n) = id.split_once('-').ok_or_else(missing)?;
    let i = n
        .parse::<usize>()
        .ok()
        .filter(|n| (1000..2000).contains(n))
        .ok_or_else(missing)?;
    if sample.split_once('-').map(|x| x.0) != Some(prefix) || n != i.to_string() {
        return Err(missing());
    }
    let first = [
        "Mira", "Sana", "Riley", "Jon", "Amara", "Theo", "Yuna", "Omar", "Lin", "Eva",
    ][i % 10];
    let last = [
        "Patel", "Chen", "Brooks", "Jones", "Lee", "Kim", "Rivera", "Nguyen", "Cruz", "Wells",
    ][i / 10 % 10];
    let name = format!("{first} {last}");
    let org = [
        "Lakeview",
        "Pine",
        "Cedar",
        "Summit",
        "Northstar",
        "Juniper",
        "Grove",
        "Sol",
        "Alpine",
        "West",
    ][i / 10 % 10];
    let field = [
        "Books",
        "Labs",
        "Design",
        "Works",
        "Transit",
        "Studios",
        "Market",
        "Foods",
        "Media",
        "Equipment",
    ][i % 10];
    let team = ["Design", "Finance", "Sales", "People", "Product"][i % 5];
    let product = [
        "Canvas tote",
        "Travel mug",
        "Day pack",
        "Notebook",
        "Desk lamp",
    ][i % 5];
    let (title, alternate) = match c.id.as_str() {
        "sales" => (
            format!("{org} {field} · renewal · {} seats", 3 + i % 85),
            "Closed",
        ),
        "issues" => (
            format!("Checkout timeout · {} reports", 1 + i % 60),
            "Resolved",
        ),
        "billing" => (
            format!("{org} {field} · USD {}", 20 + i * 19 % 8900),
            "Paid",
        ),
        "onboarding" => (format!("{name} · {team}"), "Onboarded"),
        "inventory" => (
            format!(
                "{product} · {} left",
                if i % 3 == 0 { 50 + i % 200 } else { i % 15 }
            ),
            "In stock",
        ),
        "marketing" => (format!("{product} campaign · {} clicks", i * 11), "Ended"),
        "access" => (format!("{name} · {team} tools"), "Granted"),
        "contracts" => (format!("{org} {field} · supplier agreement"), "Signed"),
        "launch" => (format!("{product} launch · {team}"), "Complete"),
        "support" => (format!("{name} · delivery question · YS-{i}"), "Resolved"),
        _ => return Err(missing()),
    };
    Ok(json!({"id":id,"title":title,"status":if i%3==0{alternate}else{status},"version":"1"}))
}
