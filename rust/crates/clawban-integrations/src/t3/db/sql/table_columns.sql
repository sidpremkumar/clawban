-- The columns of one table, to check the layout. Swift checked it only by failing to compile a query (T3TurnItemReader.compile).
SELECT name FROM pragma_table_info(?1)
