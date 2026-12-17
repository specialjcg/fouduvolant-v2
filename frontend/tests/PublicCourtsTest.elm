module PublicCourtsTest exposing (suite)

import Expect
import Test exposing (Test, describe, test)
import Types exposing (ForecastCourt, ForecastMatch)
import View.Public exposing (courtSummaries)


match : String -> String -> ForecastMatch
match id status =
    { id = id, teamA = id ++ "-A", teamB = id ++ "-B", pool = Nothing, status = status, pointsA = 0, pointsB = 0, etaMin = 10 }


schedule : List ForecastCourt
schedule =
    [ { court = "c-1", matches = [ match "done" "Done", match "live" "Playing", match "next" "Pending", match "later" "Pending" ] }
    , { court = "c-2", matches = [ match "waiting" "Pending" ] }
    , { court = "c-3", matches = [] }
    ]


suite : Test
suite =
    describe "public court summaries"
        [ test "courts are numbered in order" <|
            \_ ->
                courtSummaries schedule
                    |> List.map .label
                    |> Expect.equal [ "Terrain 1", "Terrain 2", "Terrain 3" ]
        , test "each court shows the match being played" <|
            \_ ->
                courtSummaries schedule
                    |> List.map (.playing >> Maybe.map .id)
                    |> Expect.equal [ Just "live", Nothing, Nothing ]
        , test "each court shows the next match to be called" <|
            \_ ->
                courtSummaries schedule
                    |> List.map (.next >> Maybe.map .id)
                    |> Expect.equal [ Just "next", Just "waiting", Nothing ]
        ]
