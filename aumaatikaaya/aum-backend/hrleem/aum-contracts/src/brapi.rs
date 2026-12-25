use serde::Serialize;

/// Standard metadata for a BrAPI response without messages or downloadable files.
#[derive(Serialize)]
pub struct Metadata {
    pagination: Pagination,
    status: [(); 0],
    datafiles: [(); 0],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    total_count: usize,
    page_size: usize,
    current_page: usize,
    total_pages: usize,
}

/// Return standard BrAPI response metadata for a zero-based page.
pub fn metadata(total: usize, page: usize, page_size: usize) -> Metadata {
    Metadata {
        pagination: Pagination {
            total_count: total,
            page_size,
            current_page: page,
            total_pages: if page_size == 0 {
                0
            } else {
                total.div_ceil(page_size)
            },
        },
        status: [],
        datafiles: [],
    }
}
