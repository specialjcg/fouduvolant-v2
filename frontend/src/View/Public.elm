module View.Public exposing (courtSummaries, viewPublic)

{-| Read-only public view, reached via `/?public=<tid>`. No admin controls:
just "en cours par terrain" + the searchable forecast with reassuring ETA.
Target for a big screen at the venue or a QR code at the scorer's table.
-}

import Html exposing (..)
import Html.Attributes exposing (class)
import Time
import Types exposing (..)
import Helpers exposing (clockAt)
import View.Board exposing (courtQueue)
import View.Schedule exposing (viewSchedule)


viewPublic : Time.Posix -> Time.Zone -> Sel -> Html Msg
viewPublic now zone s =
    div []
        [ div [ class "panel" ]
            [ h2 []
                [ text s.view.name
                , text " "
                , span [ class "pill" ] [ text "📺 Vue publique" ]
                ]
            ]
        , courtCards now zone s
        , viewSchedule True now zone s
        ]


{-| What a big screen shows for one court: the match on it and the next one called. -}
type alias CourtSummary =
    { label : String
    , playing : Maybe ForecastMatch
    , next : Maybe ForecastMatch
    }


courtSummaries : List ForecastCourt -> List CourtSummary
courtSummaries schedule =
    List.indexedMap
        (\index forecastCourt ->
            { label = "Terrain " ++ String.fromInt (index + 1)
            , playing = forecastCourt.matches |> List.filter (\m -> m.status == "Playing") |> List.head
            , next = courtQueue forecastCourt.court schedule |> List.head
            }
        )
        schedule


{-| One large card per court, readable from across the hall. -}
courtCards : Time.Posix -> Time.Zone -> Sel -> Html Msg
courtCards now zone s =
    div [ class "public-courts" ] (List.map (courtCard now zone) (courtSummaries s.schedule))


courtCard : Time.Posix -> Time.Zone -> CourtSummary -> Html Msg
courtCard now zone summary =
    div [ class "public-court" ]
        [ div [ class "public-court-name" ] [ text summary.label ]
        , case summary.playing of
            Just m ->
                div [ class "public-live" ] [ teams m ]

            Nothing ->
                div [ class "public-live public-free" ] [ text "Libre" ]
        , case summary.next of
            Just m ->
                div [ class "public-next" ]
                    [ span [ class "public-next-label" ] [ text ("Ensuite · vers " ++ clockAt zone now m.etaMin) ]
                    , teams m
                    ]

            Nothing ->
                text ""
        ]


teams : ForecastMatch -> Html Msg
teams m =
    div [ class "public-teams" ]
        [ div [] [ text m.teamA ]
        , div [ class "public-vs" ] [ text "contre" ]
        , div [] [ text m.teamB ]
        ]
