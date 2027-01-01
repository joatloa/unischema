-- Create table 'notes' (note)
CREATE TABLE "notes" (
    "id" varchar(36) NOT NULL PRIMARY KEY,
    "title" varchar(100) NOT NULL,
    "created_at" timestamp NOT NULL,
    "color" varchar(10) NOT NULL
);
CREATE INDEX "idx_notes_created_at" ON "notes" ("created_at");
