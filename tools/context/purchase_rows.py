"""Receipt table projection shared by SDK tests and the offline audit."""


def purchases(ann):
    """Project purchase tables only for the receipt scorer and historical baseline."""
    if "lineItems" in ann:
        return ann["lineItems"]

    def project(row):
        item = {cell["column"]: cell for cell in row["cells"]}
        if row.get("children"):
            item["modifiers"] = [project(child) for child in row["children"]]
        return item

    return [project(row) for section in ann["sections"] for table in section["tables"]
            if table["annotations"].get("role") == "line_items" for row in table["rows"]]
