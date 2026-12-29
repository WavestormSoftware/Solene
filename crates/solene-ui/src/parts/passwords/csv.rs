//! Passwords from a file that another browser or a password app exported.

use super::edit::origin;

pub(super) struct Row {
    pub origin: String,
    pub user: String,
    pub password: String,
}

/// Fields may be quoted, with doubled quotes and line ends inside.
fn cells(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![vec![String::new()]];
    let mut quoted = false;
    let mut letters = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(letter) = letters.next() {
        let row = rows.last_mut().expect("there is always a row");
        let cell = row.last_mut().expect("a row has a cell");
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                cell.push('"');
            }
            '"' if quoted || cell.is_empty() => quoted = !quoted,
            ',' if !quoted => row.push(String::new()),
            '\n' if !quoted => rows.push(vec![String::new()]),
            '\r' if !quoted => {}
            letter => cell.push(letter),
        }
    }
    rows.retain(|row| row.iter().any(|cell| !cell.is_empty()));
    rows
}

/// `None` when the first line doesn't name the columns.
pub(super) fn read(text: &str) -> Option<Vec<Row>> {
    let mut rows = cells(text).into_iter();
    let head: Vec<String> = rows
        .next()?
        .iter()
        .map(|name| name.trim().to_lowercase())
        .collect();
    let column = |names: &[&str]| head.iter().position(|name| names.contains(&name.as_str()));
    let site = column(&["url", "login_uri", "website", "origin"])?;
    let user = column(&["username", "login_username", "user", "login"])?;
    let password = column(&["password", "login_password"])?;
    Some(
        rows.filter_map(|row| {
            let password = row.get(password).filter(|text| !text.is_empty())?;
            Some(Row {
                origin: origin(row.get(site)?)?,
                user: row.get(user)?.trim().to_string(),
                password: password.clone(),
            })
        })
        .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_of_other_browsers_are_read() {
        let text = "name,url,username,password,note\n\
            Shop,https://shop.example/login,robin,\"a \"\"b\"\", c\",\n\
            App,android://x@app,robin,secret,\n\
            None,https://a.example/,x,,\r\n\
            ,http://b.example:81/,,\"two\nlines\",\n";
        let rows = read(text).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].origin, "https://shop.example");
        assert_eq!(rows[0].password, "a \"b\", c");
        assert_eq!(rows[1].password, "two\nlines");
        assert!(read("https://a.example,me,secret\n").is_none());
    }
}
