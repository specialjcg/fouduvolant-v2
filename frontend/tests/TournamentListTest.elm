module TournamentListTest exposing (suite)

import Expect
import Test exposing (Test, describe, test)
import Time
import Types exposing (Summary)
import View.List exposing (dayLabel, visibleTournaments)


tournament : String -> String -> Int -> Summary
tournament id name createdAt =
    { id = id, name = name, phase = "Draft", createdAt = createdAt }


december17 : Int
december17 =
    1797465600


tournaments : List Summary
tournaments =
    [ tournament "old" "Coupe d'automne" (december17 - 86400 * 60)
    , tournament "new" "Coupe de Noël" december17
    , tournament "mid" "Tournoi des Rapaces" (december17 - 86400 * 7)
    ]


suite : Test
suite =
    describe "tournament list"
        [ test "newest tournaments come first" <|
            \_ ->
                visibleTournaments "" tournaments
                    |> List.map .id
                    |> Expect.equal [ "new", "mid", "old" ]
        , test "the search keeps the tournaments whose name matches, ignoring case" <|
            \_ ->
                visibleTournaments "COUPE" tournaments
                    |> List.map .id
                    |> Expect.equal [ "new", "old" ]
        , test "the search ignores accents" <|
            \_ ->
                visibleTournaments "noel" tournaments
                    |> List.map .id
                    |> Expect.equal [ "new" ]
        , test "the creation day is shown as a French date" <|
            \_ ->
                dayLabel Time.utc december17
                    |> Expect.equal "17/12/2026"
        ]
