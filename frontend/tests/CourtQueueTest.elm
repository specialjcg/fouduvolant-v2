module CourtQueueTest exposing (suite)

import Expect
import Test exposing (Test, describe, test)
import Types exposing (ForecastCourt, ForecastMatch)
import View.Board exposing (courtQueue)


forecastMatch : String -> String -> Int -> ForecastMatch
forecastMatch id status etaMin =
    { id = id
    , teamA = "A"
    , teamB = "B"
    , pool = Nothing
    , status = status
    , pointsA = 0
    , pointsB = 0
    , etaMin = etaMin
    }


schedule : List ForecastCourt
schedule =
    [ { court = "court-1"
      , matches =
            [ forecastMatch "done" "Done" 0
            , forecastMatch "live" "Playing" 0
            , forecastMatch "first" "Pending" 15
            , forecastMatch "second" "Pending" 30
            , forecastMatch "third" "Pending" 45
            , forecastMatch "fourth" "Pending" 60
            ]
      }
    , { court = "court-2", matches = [ forecastMatch "elsewhere" "Pending" 15 ] }
    ]


suite : Test
suite =
    describe "courtQueue"
        [ test "lists the next three waiting matches of the court, in order" <|
            \_ ->
                courtQueue "court-1" schedule
                    |> List.map .id
                    |> Expect.equal [ "first", "second", "third" ]
        , test "is empty for a court missing from the forecast" <|
            \_ ->
                courtQueue "court-9" schedule
                    |> Expect.equal []
        , test "only takes the matches of its own court" <|
            \_ ->
                courtQueue "court-2" schedule
                    |> List.map .id
                    |> Expect.equal [ "elsewhere" ]
        ]
